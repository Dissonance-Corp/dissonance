# The nightly backups of an instance (compose.prod.yaml, docs/setup-wizard.md
# section 5): restic, and the PostgreSQL tools of the same major version as the database
# (pg_dump and pg_restore refuse a newer server).
FROM postgres:16-alpine

RUN apk add --no-cache restic

COPY backup.sh /usr/local/bin/backup
RUN chmod +x /usr/local/bin/backup

ENTRYPOINT ["/usr/local/bin/backup"]
CMD ["daemon"]
