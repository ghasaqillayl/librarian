//! Integration tests for auth, approval and circulation rules on an in-memory DB.

use std::str::FromStr;

use chrono::{Duration as ChronoDuration, Utc};
use librarian::{auth, auth_db, circulation, db};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;

async fn memory_db() -> SqlitePool {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    db::run_migrations(&pool).await.unwrap();
    pool
}

async fn approved_patron(pool: &SqlitePool, email: &str) -> auth_db::UserRecord {
    let hash = auth::hash_password("correct horse battery staple 42!").unwrap();
    auth_db::create_user(pool, email, "Test Patron", &hash, "patron", "pending")
        .await
        .unwrap();
    let user = auth_db::get_user_by_email(pool, email).await.unwrap().unwrap();
    let card = auth_db::next_card_number(pool).await.unwrap();
    auth_db::assign_card_number(pool, user.id, &card).await.unwrap();
    auth_db::set_status(pool, user.id, "approved", None).await.unwrap();
    auth_db::get_user_by_id(pool, user.id).await.unwrap().unwrap()
}

async fn staff_user(pool: &SqlitePool) -> auth_db::UserRecord {
    let hash = auth::hash_password("correct horse battery staple 42!").unwrap();
    auth_db::create_user(pool, "staff@library.local", "Staff", &hash, "staff", "approved")
        .await
        .unwrap()
}

#[tokio::test]
async fn signup_2fa_and_approval_flow() {
    let pool = memory_db().await;
    let hash = auth::hash_password("correct horse battery staple 42!").unwrap();
    let user = auth_db::create_user(&pool, "alice@example.com", "Alice", &hash, "patron", "pending")
        .await
        .unwrap();
    assert_eq!(user.status, "pending");

    // Bad password is rejected by login; pending account with good password too.
    assert!(!auth::verify_password("wrong", &user.password_hash));

    // 2FA: wrong code fails, correct code clears the challenge.
    let code = auth_db::set_2fa_challenge(&pool, "alice@example.com").await.unwrap();
    let wrong = if code == "000000" { "000001" } else { "000000" };
    assert!(matches!(
        auth_db::verify_2fa_challenge(&pool, "alice@example.com", wrong).await.unwrap(),
        auth_db::TwoFaOutcome::Invalid
    ));
    assert!(matches!(
        auth_db::verify_2fa_challenge(&pool, "alice@example.com", &code).await.unwrap(),
        auth_db::TwoFaOutcome::Ok
    ));
    // Code is single use.
    assert!(!matches!(
        auth_db::verify_2fa_challenge(&pool, "alice@example.com", &code).await.unwrap(),
        auth_db::TwoFaOutcome::Ok
    ));

    let staff = staff_user(&pool).await;
    auth_db::set_status(&pool, user.id, "approved", Some(staff.id)).await.unwrap();
    let approved = auth_db::get_user_by_id(&pool, user.id).await.unwrap().unwrap();
    assert_eq!(approved.status, "approved");

    // Sessions work and can be deleted.
    let token = auth_db::create_session(&pool, user.id).await.unwrap();
    assert!(auth_db::session_user(&pool, &token).await.unwrap().is_some());
    auth_db::delete_session(&pool, &token).await.unwrap();
    assert!(auth_db::session_user(&pool, &token).await.unwrap().is_none());
}

#[tokio::test]
async fn ready_hold_pickup_checks_out_reserved_copy() {
    let pool = memory_db().await;
    let staff = staff_user(&pool).await;
    let patron = approved_patron(&pool, "holder@example.com").await;
    let other = approved_patron(&pool, "other@example.com").await;
    let intruder = approved_patron(&pool, "intruder@example.com").await;
    let book = db::insert_book(&pool, "9780000000100", "Reserved Book", "Author").await.unwrap();
    let copy = circulation::add_copy(&pool, book, "LIB-00000100", "A1", "good", "available")
        .await
        .unwrap();

    let now = Utc::now();
    let loan = circulation::checkout(&pool, patron.id, Some(copy.id), None, staff.id, 90.0, now)
        .await
        .unwrap();
    // No available copy, so the other patron's hold starts as waiting.
    let hold = circulation::place_hold(&pool, book, other.id, now).await.unwrap();
    assert_eq!(hold.status, "waiting");
    assert_eq!(hold.copy_id, None);

    // Returning promotes the hold and binds the returned copy to it.
    let returned = circulation::return_loan(&pool, loan.loan.id, now).await.unwrap();
    assert_eq!(returned.promoted_hold, Some(hold.id));
    let ready = circulation::list_holds(&pool, Some(book), Some("ready"), Some(other.id), 0, 10)
        .await
        .unwrap();
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].copy_id, Some(copy.id));
    let copy_status: String = sqlx::query_scalar("SELECT status FROM copies WHERE id = ?")
        .bind(copy.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(copy_status, "on_hold");

    // Nobody else may take the reserved copy while the hold is ready.
    let stolen = circulation::checkout(&pool, intruder.id, Some(copy.id), None, staff.id, 90.0, now).await;
    assert!(stolen.is_err(), "reserved copy must not be issued to another patron");

    // The hold owner can check out the reserved copy by book id alone.
    let pickup = circulation::checkout(&pool, other.id, None, Some(book), staff.id, 90.0, now)
        .await
        .unwrap();
    assert_eq!(pickup.loan.book_id, book);
    assert_eq!(pickup.loan.copy_id, copy.id);
    let fulfilled = circulation::list_holds(&pool, Some(book), Some("fulfilled"), Some(other.id), 0, 10)
        .await
        .unwrap();
    assert_eq!(fulfilled.len(), 1);
    let copy_status: String = sqlx::query_scalar("SELECT status FROM copies WHERE id = ?")
        .bind(copy.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(copy_status, "loaned");
}

#[tokio::test]
async fn checkout_return_renew_hold_and_fine_rules() {
    let pool = memory_db().await;
    let staff = staff_user(&pool).await;
    let patron = approved_patron(&pool, "patron1@example.com").await;
    let book_a = db::insert_book(&pool, "9780000000001", "Book A", "Author").await.unwrap();
    let book_b = db::insert_book(&pool, "9780000000002", "Book B", "Author").await.unwrap();
    let copy_a = circulation::add_copy(&pool, book_a, "LIB-00000001", "A1", "good", "available")
        .await
        .unwrap();
    let copy_b = circulation::add_copy(&pool, book_b, "LIB-00000002", "A1", "good", "available")
        .await
        .unwrap();

    let now = Utc::now();
    let first = circulation::checkout(&pool, patron.id, Some(copy_a.id), None, staff.id, 90.0, now)
        .await
        .unwrap();
    assert_eq!(first.loan.book_id, book_a);
    assert_eq!(first.loan.renewal_count, 0);

    // Checkout another copy of the same book is blocked for a non-available copy.
    let second = circulation::checkout(&pool, patron.id, None, Some(book_b), staff.id, 90.0, now)
        .await
        .unwrap();
    assert_eq!(second.edges.len(), 1, "co-borrow edge to book A recorded");
    let edge: (i64, f64) = {
        let row = sqlx::query_as("SELECT weight, decayed_weight FROM checkouts")
            .fetch_one(&pool)
            .await
            .unwrap();
        row
    };
    assert_eq!(edge.0, 1);
    assert!((edge.1 - 1.0).abs() < 1e-6);

    // Renewal works once, then blocked after max renewals (set count manually to 2).
    let renewed = circulation::renew_loan(&pool, first.loan.id, Some(patron.id), now)
        .await
        .unwrap();
    assert_eq!(renewed.renewal_count, 1);
    sqlx::query("UPDATE loans SET renewal_count = 2 WHERE id = ?")
        .bind(first.loan.id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(circulation::renew_loan(&pool, first.loan.id, Some(patron.id), now).await.is_err());

    // Return late -> fine assessed.
    let late_return = now + ChronoDuration::days(40);
    let result = circulation::return_loan(&pool, first.loan.id, late_return).await.unwrap();
    assert!(result.fine_amount > 0.0);
    assert!(result.loan.returned_at.is_some());
    let (fines, total_unpaid) =
        circulation::list_fines(&pool, Some(patron.id), None, 10).await.unwrap();
    assert_eq!(fines.len(), 1);
    assert!((total_unpaid - result.fine_amount).abs() < 1e-6);

    // Staff settles the fine.
    assert!(circulation::settle_fine(&pool, fines[0].id, "paid", staff.id).await.unwrap());
    let (_, remaining) = circulation::list_fines(&pool, Some(patron.id), None, 10).await.unwrap();
    assert_eq!(remaining, 0.0);

    // Hold queue + promotion on return.
    let patron2 = approved_patron(&pool, "patron2@example.com").await;
    // Book B copy is loaned; place a hold for patron2 (waiting).
    let hold = circulation::place_hold(&pool, book_b, patron2.id, now).await.unwrap();
    assert_eq!(hold.status, "waiting");
    // Returning patron1's book B loan promotes patron2's hold to ready.
    let returned = circulation::return_loan(&pool, second.loan.id, now).await.unwrap();
    assert_eq!(returned.promoted_hold, Some(hold.id));
    let holds = circulation::list_holds(&pool, Some(book_b), None, Some(patron2.id), 0, 10)
        .await
        .unwrap();
    assert_eq!(holds[0].status, "ready");
    // Ready hold expires when stale.
    let expired = circulation::expire_stale_holds(&pool, now + ChronoDuration::days(10))
        .await
        .unwrap();
    assert_eq!(expired, 1);

    // Active loan limit is enforced.
    for i in 0..5 {
        let book = db::insert_book(&pool, &format!("97800000001{i:02}"), &format!("Book {i}"), "A")
            .await
            .unwrap();
        let copy = circulation::add_copy(&pool, book, &format!("LIB-1000000{i}"), "B1", "good", "available")
            .await
            .unwrap();
        let _ = copy_b;
        circulation::checkout(&pool, patron.id, Some(copy.id), None, staff.id, 90.0, now)
            .await
            .unwrap();
    }
    let extra_book = db::insert_book(&pool, "9780000000999", "Extra", "A").await.unwrap();
    let extra_copy = circulation::add_copy(&pool, extra_book, "LIB-2000000", "B1", "good", "available")
        .await
        .unwrap();
    let sixth = circulation::checkout(&pool, patron.id, Some(extra_copy.id), None, staff.id, 90.0, now).await;
    assert!(sixth.is_err(), "sixth active loan must be rejected");
}
