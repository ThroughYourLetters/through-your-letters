-- Ownership describes the upload. Later decisions belong to the moderator or policy.
CREATE OR REPLACE FUNCTION log_lettering_status_history()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    actor TEXT;
    subject TEXT;
    cause TEXT;
    decision_time TIMESTAMPTZ := clock_timestamp();
    previous_status TEXT;
BEGIN
    IF TG_OP = 'INSERT' THEN
        actor := CASE WHEN NEW.user_id IS NULL THEN 'SYSTEM' ELSE 'USER' END;
        subject := NEW.user_id::TEXT;
        cause := COALESCE(NULLIF(NEW.moderation_reason, ''), 'Upload created');
        decision_time := NEW.created_at;
    ELSE
        IF NEW.status IS NOT DISTINCT FROM OLD.status THEN
            RETURN NEW;
        END IF;
        previous_status := OLD.status;
        IF NEW.status = 'REPORTED' THEN
            actor := 'AUTO';
            cause := 'Report threshold reached';
        ELSIF NEW.moderated_by IS NOT NULL AND NEW.moderated_at IS NOT NULL THEN
            actor := 'ADMIN';
            subject := NEW.moderated_by;
            cause := NULLIF(NEW.moderation_reason, '');
            decision_time := NEW.moderated_at;
        ELSIF OLD.status = 'PENDING' AND NEW.status = 'APPROVED' THEN
            actor := 'AUTO';
            cause := CASE
                WHEN NEW.moderation_reason = 'Age policy' THEN 'Age policy'
                WHEN EXISTS (SELECT 1 FROM analysis_jobs WHERE lettering_id=NEW.id AND state='completed')
                    THEN 'Analysis completed'
                ELSE 'Immediate publication'
            END;
        ELSE
            actor := 'SYSTEM';
            cause := NULLIF(NEW.moderation_reason, '');
        END IF;
    END IF;
    INSERT INTO lettering_status_history
        (id, lettering_id, from_status, to_status, reason, actor_type, actor_sub, created_at)
    VALUES (gen_random_uuid(), NEW.id, previous_status, NEW.status, cause, actor, subject, decision_time);
    RETURN NEW;
END;
$$;
