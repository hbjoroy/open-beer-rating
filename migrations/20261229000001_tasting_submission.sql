-- An interrupted mobile submission can be retried with the same account and key.
ALTER TABLE tastings ADD COLUMN submission_id uuid;
CREATE UNIQUE INDEX tastings_user_submission ON tastings (user_id, submission_id)
    WHERE submission_id IS NOT NULL;
