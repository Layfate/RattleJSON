# Supabase drift detector

Reads every row of a Supabase table with
[supabase-rattle](https://github.com/Layfate/supabase-rattle), keeps a
snapshot of them in `<table>.snapshot.json` (keys sorted, every digit kept), and on each
later run prints a JSON Patch (RFC 6902) of what changed. It exits 1 when
something changed, so it can gate a script or a CI job.

```sh
supabase start
export SUPABASE_URL=http://127.0.0.1:54321
export SUPABASE_KEY=<the sb_secret_... key, or service_role, from `supabase status`>
cargo run --manifest-path examples/supabase/Cargo.toml -- todos       # table, then optional key column (default id)
```

Rows are keyed by their primary key, so the patch says
`/9007199254740993/done` rather than `/3/done`. RattleJSON keeps every digit
of `bigint` and `numeric` columns, which matters here: as a double,
`9007199254740993` becomes `9007199254740992` and the snapshot would mix up
rows. (That is also why the snapshot isn't RFC 8785 canonical JSON, which
rounds numbers to doubles.)

The snapshot holds what one request returns, which PostgREST caps (1,000
rows by default on Supabase); page through larger tables with `.range()`.

[The Supabase workflow](../../.github/workflows/supabase.yml) runs this
against a real local stack on every push.
