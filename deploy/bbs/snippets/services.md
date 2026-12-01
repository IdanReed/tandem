<!--
TARGET: docs/services.md
WHERE:  the "### Tracking (10300-10349)" table, after the Wealthfolio row and
        before "Todo / project org". overview-sync matches the port and the
        image tag against stacks/habits/compose.yaml; auth-column-parity
        requires `import protected` on the 10310 handle because the cell says
        FwdAuth. Copy the table row below.
-->

| Habits             | fast      | 127.0.0.1:10310 | FwdAuth + OIDC* | `ghcr.io/idanreed/habits-server:0.1.0` | Habit tracker (a Loop Habit Tracker clone), built from its own repo by Nix and published to GHCR by that repo's workflow on a `v<version>` tag (BARE tag, no `v`). One container, one SQLite file (`/mnt/fast/habits/habits.db`, `sqlite_backup`). *Two auth paths on one vhost, split by path in the Caddyfile: the Android and iPhone apps sign in through `habits-oidc.yaml` (a PUBLIC PKCE client, custom-scheme redirect `com.idanreed.habits:/oauth2redirect`, refresh tokens via `offline_access`) and POST `/api/v1/sync` with that bearer token, which the server verifies against the JWKS; every other path is forward-authed (`habits-dashboard`) and the read-only dashboard trusts `X-Authentik-Username`. Both applications are bound to `habits-users` (idan, declared, and his partner, added by hand), so no other Authentik user gets a token or the dashboard. No secrets. Boot never calls Authentik: the JWKS is fetched lazily over the tailnet (`auth.idanreed.com` pinned to `100.64.0.1`). The image has no shell; its healthcheck is `habits-server healthcheck` |
