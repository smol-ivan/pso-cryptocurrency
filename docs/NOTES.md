# Notes

Reference notes worth keeping in mind. They are not tasks or decisions; see
[`ROADMAP.md`](ROADMAP.md) for those.

## Database migrations (sqlx)

- sqlx records every applied migration, with a checksum of its content, in the
  `_sqlx_migrations` table. If you delete or edit a migration that was already
  applied, `sqlx migrate run` fails.
- **While the database holds only re-downloadable data** (market prices), it is
  fine to delete or edit migrations and rebuild with `just reset-db` (it
  already reapplies the migrations), followed by `just dev-update`. `reset-db` only drops `app_data`;
  Metabase's own database is not affected.
- **Once real experiment results are stored**, never edit or delete an applied
  migration. Every change goes into a new migration (`just migrate-new <name>`)
  with a matching `.down.sql`.
- `#[sqlx::test(migrations = "./migrations")]` tests create a fresh temporary
  database each time, so they always see the current migration set.

## Tools for quick database inspection

Options to keep in mind besides Metabase. None are installed yet; all of them
can be added to `flake.nix`.

| Tool | Type | Good for |
|---|---|---|
| `psql` (`just psql`) | CLI | Already available. Useful commands: `\dt` (list tables), `\d+ table` (describe a table), `\x` (vertical rows), `\timing` (query time). |
| pgcli | CLI | psql with autocompletion and syntax highlighting; quick queries. |
| Harlequin | TUI | Terminal SQL IDE (table browser + editor + results); needs its Postgres adapter. |
| DBeaver Community | GUI | Full database client; browses tables and generates ER diagrams, which could be useful for the report. |
| pgAdmin / Beekeeper Studio | GUI | Alternatives to DBeaver. |
| Editor plugins | Editor | VS Code (SQLTools), Neovim (vim-dadbod-ui), JetBrains database tools. |
| Metabase | Web (port 3000) | Quick charts and saved questions over the database. |
| Quarto notebooks | Analysis | Once M7 starts, most exploration can happen there with a direct Postgres connection. |
