-- Revert library policy.
DROP FUNCTION IF EXISTS effective_max_books(INTEGER);

DROP TRIGGER IF EXISTS student_profiles_apply_defaults ON student_profiles;
DROP FUNCTION IF EXISTS student_profiles_apply_defaults();

DROP TRIGGER IF EXISTS library_config_set_updated_at ON library_config;
DROP TABLE IF EXISTS library_config;
