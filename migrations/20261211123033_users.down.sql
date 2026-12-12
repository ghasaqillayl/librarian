-- Revert the users module.
-- Every other module's down migration runs first and drops its tables, so
-- set_updated_at has no dependants left at this point.
DROP TABLE IF EXISTS users CASCADE;
DROP FUNCTION IF EXISTS set_updated_at();
DROP TYPE IF EXISTS user_role CASCADE;
