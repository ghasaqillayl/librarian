# Frontend Redesign Plan — "Library Desk"

Goal: replace the default-looking admin UI with a **professional, blunt, slightly colorful** interface, and fix the
navigation and button hierarchy so every screen feels deliberate. No animations, no new dependencies, no backend/API
changes, routes stay the same.

---

## 1. What's wrong today (evidence)

| Problem | Where |
|---|---|
| Sidebar is one flat list mixing public, staff, patron and system links with no grouping | `Sidebar.tsx:34-46`, `Sidebar.tsx:57-66` |
| Cache refresh exists in 3 places (sidebar pill, catalogue header, admin tab) | `Sidebar.tsx:75-82`, `CataloguePage.tsx:147-151`, `AdminPage.tsx:326` |
| Guests see "Add book" even though `/add` is staff-only | `CataloguePage.tsx:152` vs `App.tsx:33-40` |
| `My Library` is only shown to patrons; staff are silently excluded from nav | `Sidebar.tsx:45,62` |
| Tabs are rendered as buttons (`.button.active`) | `CirculationPage.tsx:36-58`, `AdminPage.tsx:111-126`, `AnalyticsPage` |
| Primary (solid blue) button repeated on every table row | `CirculationPage.tsx:302-308` (Return), `CirculationPage.tsx:497-505` (Mark paid) |
| "Delete book" sits next to "Place hold" in the page header | `BookDetailPage.tsx:227-238` |
| Login/signup pages still render the full dark sidebar | `App.tsx:23-25` |
| Sidebar search + page filters + cache pill + user block all compete for attention | `Sidebar.tsx:48-115` |
| Mobile turns 8 nav links into a wrapping row | `styles.css:452-481` |
| Emoji book fallback and mixed pill/rounded/rectangular styling | `Cover.tsx`, `styles.css` |
| Hard-coded colors and inline `style={{}}` scattered across pages | e.g. `CataloguePage.tsx:218,250`, `CirculationPage.tsx:253,364,457` |
| Content capped at 1100px with 2rem padding; tables cramped, filters crammed into one panel | `styles.css:165-170`, `CataloguePage.tsx:159-262` |

Design rule for the rebuild: **every control must have exactly one obvious level and one obvious home.**

---

## 2. Theme: professional, blunt, slightly colorful

### 2.1 Principles

- **Blunt:** flat surfaces, 1px rules, square-ish 4px corners, no shadows, no gradients, no transitions or keyframes.
  Bold weight contrast instead of decoration. Short, imperative labels ("Return", "Apply", "Add copy").
- **Professional:** dense, scannable tables; tabular numerals; consistent page headers with a bottom rule; muted
  metadata; color used for meaning (group, status, chart series) not decoration.
- **Slightly colorful:** one dominant ink + cobalt base, warm paper canvas, and **five section accents** used as 3px
  rules, dots, KPI top-borders and tab underlines. Small doses, strong placement.

### 2.2 Tokens (in `tokens.css`)

```
Surfaces    --ink #14161A   --paper #F3F2EE   --surface #FFFFFF
            --line #DAD8D0  --line-strong #B9B6AB
Text        --text #1B1D21  --muted #5F636B    --faint #858891
Brand       --accent #2348C7 --accent-hover #1B3AA6 --on-accent #FFFFFF
Sections    --c-catalogue #2348C7  --c-desk #B93C15  --c-account #1F6B43
            --c-insights #11666A   --c-admin #6D2C63
Sidebar     --sidebar #14161A --sidebar-text #D9DBE0 --sidebar-muted #8B8F98
            --sidebar-active #23262D
Sidebar tints (for legibility on dark): cobalt #7C9BFF, vermilion #FF8A5C,
            green #5BC48C, teal #4FC3C7, plum #D48BC8
Status      ok  fg #14532D / bg #E3F3E7 / border #B7DFC2
            warn fg #7A4A00 / bg #FBEFD5 / border #EAD29A
            bad fg #8F1D1D / bg #FBE5E2 / border #EFC0BA
            info fg #1E3A8A / bg #E4EBFC / border #BFD0F5
            neutral fg #3F424A / bg #ECEBE6 / border #D6D4CC
Charts      cobalt, vermilion, teal, green, plum, ochre #A8741A
Shape       --radius 4px, --radius-sm 3px; no shadow tokens, no motion tokens
```

### 2.3 Typography & density

- System UI stack (`system-ui, "Segoe UI", ...`), no webfont dependency. Mono for ISBN, barcode, IDs.
- `h1` 1.65rem / 700 / -0.01em tracking; section label (`.eyebrow`) 0.7rem / 700 / uppercase / 0.08em; body 0.925rem;
  small 0.8rem; numbers use `font-variant-numeric: tabular-nums`.
- Page padding 28px 36px, content max-width 1240px, panel padding 18px 20px, spacing on a 4px grid.
- Badges become rectangular tags (3px radius, uppercase 0.7rem, 600 weight), not pills. Availability uses
  green/amber/red tags; role uses neutral/info tags.

### 2.4 Cover placeholder

Replace the 📖 emoji in `Cover.tsx` with a flat typographic monogram (title initial on neutral surface with 1px
rule). No emoji anywhere in the chrome.

---

## 3. Navigation redesign

### 3.1 Sidebar structure (grouped, role-aware)

```
[L] LIBRARIAN
    Catalogue & circulation

[Quick jump: title or author………  Ctrl K]

CATALOGUE  ▪ cobalt
  Catalogue
  Title range

DESK  ▪ vermilion            (staff+)
  Circulation
  Copies

INSIGHTS  ▪ teal             (staff+)
  Analytics

ADMINISTRATION  ▪ plum       (staff+)
  Admin

MY ACCOUNT  ▪ green          (any signed-in user)
  My Library

──────────────────────────────
System stats                 (quiet footer link, public)
● Cache v12 · fresh         (read-only status, no button)
[MD] Maya Dutta             (initials tile)
     patron · LIB-P-000042
     Log out (ghost)
```

Guest footer: **Log in** (primary) + **Create account** (ghost). No nav links for auth.

Rules:
- Group labels and groups only render when they contain visible items. Role filtering lives in one config array, not
  ad-hoc `isStaff &&` checks in JSX.
- **Remove from nav:** `Add book` (it's a create action → becomes a staff-only primary button on the Catalogue
  header), the sidebar refresh button, "admin tools enabled".
- **Single home for cache refresh:** Admin → Catalogue cache tab. Sidebar pill becomes read-only; Catalogue header
  loses "Refresh catalogue".
- **My Library** visible to all authenticated users (route already allows admin/staff/patron).
- System stats moves to the quiet footer (it is a DSA showcase, not a daily task).

### 3.2 Active & hover states

- Active item: `--sidebar-active` background, white text, 3px left bar in the group's tint. Not a solid blue block.
- Hover: subtle white 6% overlay; focus-visible 2px accent outline.
- Group headers: 6px colored square + uppercase muted label.
- Sidebar quick search keeps current debounce logic, restyled as an inset dark field with results as flat rows
  (title + mono ID · author).

### 3.3 Mobile (≤ 900px)

- Sidebar becomes a top bar: brand + "Menu" toggle + auth action. Menu opens a static (non-animated) panel listing
  the grouped nav + search. Close on route change. No wrapping link rows.
- Auth pages (`/login`, `/signup`) use a separate minimal `AuthLayout`: centered 400px card, brand, "← Back to
  catalogue". No sidebar.

### 3.4 Tabs vs segmented controls

- **Page tabs** (Circulation: Checkout / Loans / Holds / Fines; Admin: Pending / Users / Staff / Cache) become a real
  underline tab strip: 1px bottom rule, active tab gets 2px accent underline, `role="tablist"` / `role="tab"` /
  `aria-selected`. Optional count badges on tabs where cheap (e.g. Pending count).
- **Range filters** (Analytics 7/30/90 days) become a `.segmented` bordered group with the active segment in ink.
- Never reuse `.button.active` for either.

---

## 4. Button hierarchy and placement

### 4.1 Levels

| Level | Look | Use |
|---|---|---|
| Primary | solid `--accent`, white text | **One per region** (page header or panel). The single action the screen exists for. |
| Secondary | white surface, 1px `--line-strong`, ink text | Default action, table row actions, filter Apply. |
| Ghost | borderless text | Cancel, Clear, Back, inline links, Log out. |
| Danger | white surface, red border/text | Destructive. **Solid red only inside a confirmation step.** |
| Row (`sm`) | 28px tall, 0.8rem | Table row actions only. |

### 4.2 Placement rules

- **Page header:** title + one-line subtitle left; actions right, primary first then secondary. Destructive actions
  never appear here. On Catalogue: staff see `Add book` (primary); guests see nothing.
- **Tables:** row actions are right-aligned `sm` secondary buttons, max two visible; destructive is a danger `sm`
  button and last. In Circulation Loans: Return = secondary, Renew = ghost. In Fines: Mark paid = secondary,
  Waive = ghost. No solid blue wall down a table.
- **Forms:** actions at the bottom-left of the form: primary submit, then ghost cancel/reset. Filter bars:
  `Apply` secondary (unless filtering is the page's only action), `Clear` ghost.
- **Destructive actions** move to a dedicated "Danger zone" section at the bottom (Book detail: Delete book moves
  out of the header). Replace `window.confirm` with an inline confirm state on the button ("Delete book" →
  "Confirm delete" + "Cancel") or a small static dialog; no animation.
- **Loading states:** button label changes in place (`Checking out…`), never a second spinner element.
- **Inline styles:** all `style={{}}` on layout/controls replaced with classes; remaining dynamic values (bar widths,
  chart geometry) stay inline.

### 4.3 Consolidated actions per page

| Removed / moved | New home |
|---|---|
| Sidebar "Refresh" button | Admin → Catalogue cache (only place) |
| Catalogue header "Refresh catalogue" | same |
| Sidebar "Add book" link | Catalogue header primary (staff+) |
| Sidebar "admin tools enabled" | removed |
| Book detail header "Delete book" | bottom Danger zone (staff+) |
| Analytics / Circulation / Admin tabs-as-buttons | `Tabs` component |
| Login/Signup nav links in sidebar | guest footer buttons |

---

## 5. Page-by-page redesign

1. **Catalogue**
   - Header: `Catalogue`, count + active filter count; staff primary `Add book`.
   - `FilterBar`: row 1 = wide search + Sort right-aligned; row 2 = Author, Genre, Language, Year from/to,
     `Available only` toggle; actions right = `Apply` (secondary) + `Clear` (ghost). Active filters appear as
     removable chips below the bar with a "Clear all" ghost link.
   - Table: collapse Cover+Title+Author into one `Book` column (32×44 cover, bold title link, author muted, ISBN mono
     small). Columns: Book | Year | Lang | Genres | Availability. Fewer columns, one scan line per book.
   - Availability: green tag when available, red tag when all out, neutral "No copies" when zero.
   - Shared `Pagination`: "Showing 1–20 of 12,431" left, `Prev` `Page 1 / 622` `Next` right.

2. **Book detail**
   - Header: ghost back link; 120×180 cover; title, author, meta line (ISBN mono, book ID, year, language, publisher);
     tag row (genres + availability). Primary action: patron `Place hold` (disabled with reason when 0 copies);
     staff `Check out` anchor jumping to the Copies panel.
   - Body order: Copies panel (staff: table + patron-search quick checkout instead of raw patron ID) → two-column
     Neighbours / Recommendations (half-life select in panel head) → two-column Shortest path / Admin override →
     Danger zone (`Delete book`, staff+).
   - Subjects panel stays, above copies, with scrollable tag rows.

3. **Circulation**
   - Underline tabs: Checkout | Loans | Holds | Fines.
   - Checkout: two side-by-side panels — "Patron" (search + selected patron card + change) and "Item" (copy
     barcode/ID or book ID, with policy hint as muted text); primary `Check out` in the form footer.
   - Loans / Holds / Fines: toolbar (segmented status filter + search) sits above the table, not inside a panel
     wrapper; tables use `sm` row actions; overdue rows get a red left rule and red due date. Fines toolbar shows
     `Unpaid total £X.XX` right-aligned as a bold figure.
   - Result notices (success/error) render as a top `Notice` banner under the header instead of loose paragraphs.

4. **Admin**
   - Underline tabs: Pending approvals (count) | All users | Staff management (admin) | Catalogue cache.
   - Header subtitle tightened. Tab panels each have a clear empty state ("Queue clear — no pending signups.").
   - Staff management: `Add staff` button in the panel head toggles the create form (same pattern as Copies); list
     becomes a table (name, email, status) for consistency.
   - Catalogue cache: KPI row (version, last refresh, sync state, DB books/edges, memory books/edges) + primary
     `Refresh catalogue` + hint text. This is the only refresh control in the app.

5. **Copies inventory**
   - Header primary `Add copy` toggles the form panel (existing pattern, restyled).
   - `FilterBar` with search, status, condition, available toggle.
   - Table: condition/status inline selects restyled compact and borderless-feeling (still real `<select>` for
     accessibility). Shared `Pagination`.

6. **My Library**
   - KPI strip: Active loans | Holds | Unpaid fines (bold, red when > 0).
   - Active loans table (secondary `Renew` row action), then two-column My holds / My fines, then Loan history.
   - Empty state: "No books checked out." + primary `Browse catalogue`.

7. **Analytics**
   - Header with segmented period control (7 / 30 / 90 days).
   - KPI cards get colored 3px top rules mapped to meaning (loans = cobalt, overdue = vermilion, fines = ochre,
     inventory = green, patrons = plum).
   - Chart palette from `--chart-*`; panels aligned on a consistent 2-col grid; section titles use `.eyebrow` above
     the figure where helpful. Keep the existing inline SVG chart, restyled.

8. **Login / Signup**
   - `AuthLayout` (no sidebar). Card 400px: brand mark, title, subtitle, fields, error `Notice`, primary submit,
     secondary link to the other flow.
   - Signup: step indicator as a simple 3-item text trail (Details → Verify → Approval), strength meter recolored
     from tokens, awaiting-approval panel with ghost `Back to login`.

9. **Add book / Title range / System stats / 403 / 404**
   - Same header pattern; back links become ghost links; forms use the shared panel + footer actions.
   - Range page retitled **Title range**; single-row form (From / To + primary `Show range`).
   - Stats: grouped KPI grids with `.eyebrow` section headings, quiet link to Analytics.
   - 403/404: centered flat panel, title, one line, primary `Back to catalogue`.

---

## 6. Code organization

No new npm dependencies. Keep plain CSS. Split the 756-line `styles.css` (entry keeps `@import`s):

```
frontend/src/styles/
  tokens.css       :root variables (colors, type, spacing, radius)
  base.css         reset, typography, links, focus-visible, tables default
  layout.css       app shell, sidebar, groups, mobile top bar, auth layout, page header
  components.css   buttons, tabs, segmented, tags, notice, panel, filter bar, toolbar,
                   pagination, empty state, KPI card, forms, tables, charts
  pages.css        page-specific exceptions only (book detail, circulation, analytics)
```

New small primitives in `frontend/src/components/ui/` (enforce consistency, remove repeated class strings):

- `Button.tsx` — `variant: primary | secondary | ghost | danger`, `size: md | sm`
- `PageHeader.tsx` — title, subtitle, actions, optional back
- `Tabs.tsx` — tablist with active underline + optional count
- `Notice.tsx` — success | error banner (`role="status"` / `role="alert"`)
- `Tag.tsx` — tone: ok | warn | bad | info | neutral, or section tint
- `Pagination.tsx` — range text + Prev / page indicator / Next
- `EmptyState.tsx` — title, optional line, optional action
- `Field.tsx` — label + control + optional hint wrapper (for consistent form rows)
- `AppLayout.tsx` / `AuthLayout.tsx`; `Sidebar.tsx` refactored to render from a single nav-group config.

Existing `BookTable.tsx`, `Cover.tsx`, `RequireAuth.tsx` updated to the new classes/primitives.

---

## 7. Delivery phases

| Phase | Scope | Exit criteria |
|---|---|---|
| **1 — Foundation** | Tokens, base, layout CSS; `AppLayout`/`AuthLayout`; Sidebar regroup + active states + mobile menu; UI primitives; auth pages drop the sidebar. | App renders with new shell; auth pages centered; guest/staff/patron see the correct groups; `npm run build` clean. |
| **2 — Nav & buttons** | PageHeaders, Tabs component replacing button tabs, button variants applied across every page, cache refresh consolidated, Add book moved, Delete moved to danger zone, inline styles removed. | One primary per region; no `.button.active`; one refresh control; role-aware header actions. |
| **3 — Page layouts** | Catalogue filter bar + collapsed book column, Book detail reorder, Circulation two-panel checkout + toolbars, Admin/Staff/Cache restructure, Copies/My Library/Analytics, misc pages. | Every page matches section 5; shared Pagination/EmptyState/Tag used throughout. |
| **4 — Polish & verify** | Contrast + focus pass, 360/768/1280 checks, mojibake/encoding text cleanup, remove unused CSS, final build. | Section 8 checklist passes. |

Order inside phases: shell/styles first, then components, then pages one at a time so the app is always buildable.

---

## 8. Acceptance checklist

- [ ] Guest nav: Catalogue, Title range, footer System stats + Log in / Create account. No staff or patron links, no "Add book".
- [ ] Patron nav: Catalogue, Title range, My Library, footer user block. No Desk/Insights/Admin groups.
- [ ] Staff nav: Catalogue, Title range, Desk (Circulation, Copies), Insights (Analytics), Administration (Admin), My Library.
- [ ] Admin sees Staff management tab; staff do not.
- [ ] Sidebar shows read-only cache status; `Refresh catalogue` exists only in Admin → Catalogue cache.
- [ ] Circulation, Admin and Analytics use tabs/segmented controls, not buttons.
- [ ] Table rows use `sm` secondary/ghost actions; no primary button repeats down a table.
- [ ] Book detail Delete lives in a bottom Danger zone; no destructive action in a header.
- [ ] Login/Signup render without the sidebar; auth errors render as notices.
- [ ] No `transition`, `animation`, `@keyframes`, or box-shadow anywhere in CSS.
- [ ] No hard-coded hex outside `tokens.css`; no `style={{}}` on layout/controls except dynamic chart/bar widths.
- [ ] Cover placeholder is a typographic monogram (no emoji).
- [ ] Keyboard: visible focus rings, tabs operable with roles/aria-selected, nav links expose `aria-current="page"`.
- [ ] Contrast AA for text/badges; status never communicated by color alone (always has a text label).
- [ ] Layout holds at 360px, 768px and 1280px; no horizontal page scroll (tables scroll inside `.table-wrap`).
- [ ] `cd frontend && npm run build` passes (`tsc --noEmit && vite build`).
- [ ] Manual smoke: guest browse → login as seat → catalogue → book detail → circulation checkout/return → admin cache → analytics → logout.

## 9. Out of scope

- Backend/API or data-structure changes, new routes, URL parameter changes.
- New npm packages, CSS frameworks, icon libraries, webfonts.
- Dark mode, animations, toast systems, drag-and-drop, virtualized tables.
