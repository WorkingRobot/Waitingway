CREATE INDEX duty_recaps_start_time_index ON duty_recaps USING brin (start_time) WITH (autosummarize = on);
CREATE INDEX duty_pops_time_index ON duty_pops USING brin (time) WITH (autosummarize = on);
CREATE INDEX duty_updates_time_index ON duty_updates USING brin (time) WITH (autosummarize = on);

ALTER TABLE duty_recaps SET (autovacuum_analyze_scale_factor = 0.01);
ALTER TABLE duty_pops SET (autovacuum_analyze_scale_factor = 0.01);
ALTER TABLE duty_updates SET (autovacuum_analyze_scale_factor = 0.01);
ANALYZE duty_recaps, duty_pops, duty_updates;

CREATE TABLE contents
(
    content_id      SMALLINT    PRIMARY KEY,
    level           SMALLINT    NOT NULL,
    expansion_id    SMALLINT    NOT NULL
);

--

CREATE MATERIALIZED VIEW duty_stats AS
    WITH queues AS (
        SELECT
            w.region_id,
            r.queued_roulette AS roulette_id,
            CASE WHEN r.queued_roulette IS NULL THEN r.queued_content[1] END AS content_id,
            j.role,
            r.user_id,
            EXTRACT(HOUR FROM r.start_time)::int AS start_hour,
            p.time AS pop_time,
            EXTRACT(EPOCH FROM p.time - r.start_time)::double precision AS wait
        FROM duty_recaps r
        CROSS JOIN LATERAL (
            SELECT min(time) AS time
            FROM duty_pops
            WHERE recap_id = r.id
        ) p
        JOIN worlds w ON w.world_id = r.world_id
        JOIN jobs j ON j.id = r.queued_job
        WHERE r.start_time >= now() AT TIME ZONE 'UTC' - interval '8 weeks'
        AND r.party_members IS NULL
        AND CASE WHEN r.queued_roulette IS NULL
            THEN cardinality(r.queued_content) = 1 AND (r.queued_flags >> 9) & 15 <> 0
            ELSE r.start_time >= now() AT TIME ZONE 'UTC' - interval '4 weeks'
        END
    ),
    stats AS (
        SELECT
            region_id,
            roulette_id,
            content_id,
            role,
            hour,
            count(*) AS queues,
            count(wait) AS pops,
            count(wait) >= 5 AND count(DISTINCT user_id) FILTER (WHERE wait IS NOT NULL) >= 2 AS enough,
            percentile_cont(0.5) WITHIN GROUP (ORDER BY wait) AS wait,
            percentile_cont(0.8) WITHIN GROUP (ORDER BY wait) AS slow_wait,
            max(pop_time) AS last_pop
        FROM queues
        CROSS JOIN LATERAL (
            SELECT ((start_hour + o + 24) % 24)::smallint AS hour
            FROM (VALUES (NULL), (-1), (0), (1)) s(o)
        ) h
        GROUP BY GROUPING SETS (
            (region_id, roulette_id, content_id, hour),
            (region_id, roulette_id, content_id, hour, role)
        )
        HAVING (GROUPING(role) = 1 OR role IS NOT NULL)
        AND count(*) >= 5
        AND count(DISTINCT user_id) >= 2
    )
    SELECT
        ROW(region_id, roulette_id, content_id, role, hour)::text AS key,
        region_id,
        roulette_id,
        content_id,
        role,
        hour,
        queues,
        CASE WHEN enough OR pops = 0 THEN pops END AS pops,
        CASE WHEN enough THEN wait END AS wait,
        CASE WHEN enough THEN slow_wait END AS slow_wait,
        CASE WHEN enough AND hour IS NULL THEN date_trunc('hour', last_pop) END AS last_pop
    FROM stats;

CREATE UNIQUE INDEX ON duty_stats(key);

--

CREATE MATERIALIZED VIEW duty_details AS
    WITH queues AS MATERIALIZED (
        SELECT
            w.region_id,
            r.queued_roulette AS roulette_id,
            CASE WHEN r.queued_roulette IS NULL AND cardinality(r.queued_content) = 1 THEN r.queued_content[1] END AS content_id,
            j.role,
            r.queued_job AS job_id,
            r.user_id,
            r.start_time,
            EXTRACT(HOUR FROM r.start_time)::int AS start_hour,
            EXTRACT(EPOCH FROM p.time - r.start_time)::double precision AS wait,
            EXTRACT(EPOCH FROM COALESCE(p.time, r.end_time) - r.start_time)::double precision AS total,
            p.pops,
            p.content AS popped_content,
            u.position,
            u.estimate,
            cardinality(r.party_members) AS party,
            max(cardinality(r.party_members)) OVER (PARTITION BY r.queued_roulette) AS full_party,
            r.queued_flags & 64 <> 0 AS join_in_progress,
            (r.queued_flags >> 9) & 15 AS languages,
            r.queued_level = cap.level AND NOT EXISTS (
                SELECT FROM unnest(r.party_members) m WHERE m.level <> cap.level
            ) AS at_cap,
            r.start_time >= now() AT TIME ZONE 'UTC' - interval '4 weeks' AS recent
        FROM duty_recaps r
        LEFT JOIN (
            SELECT
                recap_id,
                min(time) AS time,
                count(*) AS pops,
                (array_agg(content ORDER BY time DESC) FILTER (WHERE content IS NOT NULL))[1] AS content
            FROM duty_pops
            WHERE time >= date_trunc('week', now() AT TIME ZONE 'UTC') - interval '12 weeks'
            GROUP BY recap_id
        ) p ON p.recap_id = r.id
        LEFT JOIN (
            SELECT
                recap_id,
                (array_agg(position ORDER BY time) FILTER (WHERE position BETWEEN 1 AND 253))[1] AS position,
                (array_agg(wait_time ORDER BY time) FILTER (WHERE wait_time <> 255))[1] AS estimate
            FROM duty_updates
            WHERE time >= now() AT TIME ZONE 'UTC' - interval '8 weeks'
            AND NOT reserving
            GROUP BY recap_id
        ) u ON u.recap_id = r.id
        JOIN worlds w ON w.world_id = r.world_id
        JOIN jobs j ON j.id = r.queued_job
        CROSS JOIN (SELECT max(level) AS level FROM contents) cap
        WHERE r.start_time >= date_trunc('week', now() AT TIME ZONE 'UTC') - interval '12 weeks'
        AND (r.queued_roulette IS NOT NULL OR (r.queued_flags >> 9) & 15 <> 0)
    ),
    solo AS MATERIALIZED (
        SELECT * FROM queues
        WHERE party IS NULL
        AND (recent OR start_time >= now() AT TIME ZONE 'UTC' - interval '8 weeks' AND content_id IS NOT NULL)
        AND (roulette_id IS NOT NULL OR content_id IS NOT NULL)
    ),
    hours AS (
        SELECT solo.*, (start_hour + o + 24) % 24 AS hour
        FROM solo
        CROSS JOIN (VALUES (-1), (0), (1)) s(o)
    ),
    samples AS (
        SELECT region_id, roulette_id, content_id, role, user_id, s.*
        FROM hours
        CROSS JOIN LATERAL (VALUES
            ('spread', hour, CASE WHEN roulette_id IS NOT NULL THEN wait END),
            ('line', hour, position)
        ) s(kind, bucket, value)

        UNION ALL
        SELECT region_id, roulette_id, content_id, role, user_id, s.*
        FROM solo
        CROSS JOIN LATERAL (VALUES
            ('position', (SELECT max(b) FROM unnest(ARRAY[1, 2, 6, 11, 21, 41]) b WHERE b <= position), wait),
            ('estimate', (SELECT max(b) FROM unnest(ARRAY[1, 2, 4, 6, 8, 11, 16]) b WHERE b <= estimate AND estimate <= 30), wait),
            ('remaining', 2, wait - 120),
            ('remaining', 5, wait - 300),
            ('remaining', 10, wait - 600),
            ('remaining', 15, wait - 900),
            ('remaining', 20, wait - 1200),
            ('repopped', 0, nullif(pops - 1, 0)),
            ('join', CASE WHEN roulette_id IS NOT NULL THEN join_in_progress::int END, wait),
            ('language', CASE WHEN roulette_id IS NOT NULL AND languages IN (1, 2, 4, 8, 15) THEN (languages = 15)::int END, wait),
            ('waiting', CASE WHEN roulette_id IS NOT NULL THEN 0 END, least(total, 7200))
        ) s(kind, bucket, value)

        UNION ALL
        SELECT region_id, roulette_id, content_id, role, user_id, s.*
        FROM queues
        CROSS JOIN LATERAL (VALUES
            ('week', CASE WHEN party IS NULL AND start_time < date_trunc('week', now() AT TIME ZONE 'UTC') THEN (start_time::date - '1970-01-05'::date) / 7 END, wait),
            ('party', CASE WHEN recent AND roulette_id IS NOT NULL AND (party IS NULL OR party < full_party) THEN (party IS NOT NULL)::int END, wait),
            ('makeup', CASE WHEN recent AND roulette_id IS NOT NULL THEN (party IS NOT NULL)::int END, 0)
        ) s(kind, bucket, value)
        WHERE roulette_id IS NOT NULL OR content_id IS NOT NULL
    ),
    details AS (
        SELECT
            kind, region_id, roulette_id, content_id, role, bucket, count(*) AS queues,
            CASE
                WHEN kind = 'spread' THEN percentile_cont((SELECT array_agg(i / 20.0::float8) FROM generate_series(1, 19) i)) WITHIN GROUP (ORDER BY value)
                WHEN kind = 'waiting' THEN ARRAY[sum(value)]
                WHEN kind NOT IN ('repopped', 'makeup') THEN ARRAY[percentile_cont(0.5) WITHIN GROUP (ORDER BY value)]
            END AS waits
        FROM samples
        WHERE bucket IS NOT NULL AND value >= 0
        GROUP BY kind, region_id, roulette_id, content_id, bucket, GROUPING SETS ((), (role))
        HAVING (role IS NOT NULL OR GROUPING(role) = 1 AND kind IN ('spread', 'week', 'repopped', 'party'))
        AND count(*) >= CASE kind WHEN 'spread' THEN 10 WHEN 'join' THEN 30 WHEN 'language' THEN 30 WHEN 'waiting' THEN 30 ELSE 5 END
        AND count(DISTINCT user_id) >= CASE kind WHEN 'spread' THEN 5 WHEN 'join' THEN 10 WHEN 'language' THEN 10 ELSE 2 END

        UNION ALL
        SELECT 'shape', region_id, NULL, NULL, u.role, hour, count(*), ARRAY[percentile_cont(0.5) WITHIN GROUP (ORDER BY ln(h.wait + 5) - ln(u.wait + 5))]
        FROM hours h
        JOIN (
            SELECT region_id, content_id, role, GROUPING(role) AS every_role, percentile_cont(0.5) WITHIN GROUP (ORDER BY wait) AS wait
            FROM solo
            WHERE content_id IS NOT NULL
            GROUP BY region_id, content_id, GROUPING SETS ((), (role))
        ) u USING (region_id, content_id)
        WHERE h.wait IS NOT NULL AND (every_role = 1 OR u.role = h.role)
        GROUP BY region_id, every_role, u.role, hour
        HAVING count(*) >= 20

        UNION ALL
        SELECT kind, region_id, s.roulette_id, s.content_id, s.role, bucket, count(DISTINCT (user_id, (start_time - interval '15 hours')::date)), NULL
        FROM queues q
        CROSS JOIN LATERAL (VALUES
            ('players', q.roulette_id, q.content_id, NULL, NULL, q.roulette_id IS NOT NULL OR q.content_id IS NOT NULL),
            ('players', q.roulette_id, q.content_id, q.role, NULL, q.role IS NOT NULL AND (q.roulette_id IS NOT NULL OR q.content_id IS NOT NULL)),
            ('specific', NULL, NULL, NULL, NULL, q.roulette_id IS NULL),
            ('job', NULL, NULL, NULL, job_id, q.roulette_id IS NOT NULL AND q.role IS NOT NULL),
            ('hour', NULL, NULL, NULL, start_hour, true)
        ) s(kind, roulette_id, content_id, role, bucket, counted)
        WHERE recent AND counted
        GROUP BY 1, 2, 3, 4, 5, 6
        HAVING count(DISTINCT (user_id, (start_time - interval '15 hours')::date)) >= 5 AND count(DISTINCT user_id) >= 2

        UNION ALL
        SELECT 'total', region_id, NULL, NULL, NULL, NULL, count(*), NULL
        FROM queues
        WHERE recent
        GROUP BY region_id
        HAVING count(*) >= 5 AND count(DISTINCT user_id) >= 2

        UNION ALL
        SELECT
            CASE GROUPING(popped_content, expansion_id) WHEN 1 THEN 'content' WHEN 2 THEN 'expansion' ELSE 'contents' END || CASE WHEN cap THEN '_cap' ELSE '' END,
            region_id, roulette_id, popped_content, NULL, expansion_id, count(*), NULL
        FROM queues
        LEFT JOIN contents c ON c.content_id = popped_content
        CROSS JOIN (VALUES (false), (true)) s(cap)
        WHERE recent AND roulette_id IS NOT NULL AND popped_content IS NOT NULL AND (at_cap OR NOT cap)
        GROUP BY region_id, roulette_id, cap, GROUPING SETS ((), (popped_content), (expansion_id))
        HAVING count(*) >= 5 AND count(DISTINCT user_id) >= 2
    )
    SELECT
        ROW(kind, region_id, roulette_id, content_id, role, bucket)::text AS key,
        kind,
        region_id,
        roulette_id,
        content_id,
        role,
        bucket::smallint AS bucket,
        queues,
        waits
    FROM details;

CREATE UNIQUE INDEX ON duty_details(key);

--

CREATE MATERIALIZED VIEW duty_joins AS
    SELECT
        w.region_id,
        r.queued_roulette AS roulette_id,
        count(DISTINCT r.id) AS queues,
        count(DISTINCT r.id) FILTER (WHERE r.queued_flags & 64 <> 0) AS enabled,
        count(p.recap_id) FILTER (WHERE r.queued_flags & 64 <> 0) AS pops,
        count(p.recap_id) FILTER (WHERE r.queued_flags & p.flags & 64 <> 0) AS in_progress
    FROM duty_recaps r
    JOIN worlds w ON w.world_id = r.world_id
    LEFT JOIN duty_pops p ON p.recap_id = r.id AND p.time >= now() AT TIME ZONE 'UTC' - interval '6 months'
    WHERE r.start_time >= now() AT TIME ZONE 'UTC' - interval '6 months'
    AND r.queued_roulette IS NOT NULL
    GROUP BY w.region_id, r.queued_roulette
    HAVING count(p.recap_id) FILTER (WHERE r.queued_flags & 64 <> 0) >= 100
    AND count(p.recap_id) FILTER (WHERE r.queued_flags & p.flags & 64 <> 0) >= 5
    AND count(DISTINCT r.user_id) FILTER (WHERE r.queued_flags & p.flags & 64 <> 0) >= 2;

CREATE UNIQUE INDEX ON duty_joins(region_id, roulette_id);
