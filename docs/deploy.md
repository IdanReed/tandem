# Deploying the server to the homeserver (M5)

The sync server and dashboard run as one container on the homeserver's services VM. The homeserver is configured from **BBS** (`~/local/projects/server/BasicBastardSelfhosted`). Everything BBS needs is drafted in this repo under `deploy/bbs/`:

- **Whole files** sit at the same paths they will have in BBS.
- **`deploy/bbs/snippets/`** holds the additions to shared BBS files. Each snippet names its target file and where it goes in a header comment.

Every outward step needs explicit approval: publishing the image, pushing BBS, and running `nrs-vps` / `nrs-vm`. Values marked **[CONFIRM]** are drafts waiting for a decision.

## What gets deployed

| Piece | Where | Auth |
|---|---|---|
| `tandem` container (`ghcr.io/idanreed/tandem-server`) | services VM, `127.0.0.1:10310` → `:8080`, data in `/mnt/fast/tandem` | — |
| `https://tandem.svc.idanreed.com/api/*`, `/healthz` | Caddy, no forward auth | `/api/*`: bearer JWT from Authentik, verified by the server. `/healthz`: none |
| `https://tandem.svc.idanreed.com/` (everything else: the dashboard) | Caddy, `import protected` | Authentik forward auth (`tandem-dashboard`) |
| Authentik application `tandem` (provider `tandem-mobile`) | VPS blueprint `tandem-oidc.yaml` | Public client, Auth Code + PKCE, refresh tokens |
| Group `tandem-users` | VPS blueprint `headscale-oidc.yaml` | Both applications are bound to it |

| File in this repo | BBS path |
|---|---|
| `deploy/bbs/stacks/tandem/compose.yaml` | `stacks/tandem/compose.yaml` |
| `deploy/bbs/stacks/tandem/egress.nix` | `stacks/tandem/egress.nix` |
| `deploy/bbs/headscale-vps/authentik/blueprints/custom/tandem-oidc.yaml` | same |
| `deploy/bbs/snippets/komodo-sync-stacks.toml` | → `komodo/sync/stacks.toml` |
| `deploy/bbs/snippets/caddy-Caddyfile.caddyfile` | → `stacks/caddy/Caddyfile` |
| `deploy/bbs/snippets/authentik-forward-auth.yaml` (3 hunks) | → `headscale-vps/authentik/blueprints/custom/forward-auth.yaml` |
| `deploy/bbs/snippets/authentik-headscale-oidc.yaml` (2 hunks) | → `headscale-vps/authentik/blueprints/custom/headscale-oidc.yaml` |
| `deploy/bbs/snippets/backup-prepare.sh` | → `nixos/backup-prepare.sh` |
| `deploy/bbs/snippets/generate-stack-dirs.py` (2 hunks) | → `nixos/generate-stack-dirs.py` |
| `deploy/bbs/snippets/services.md` | → `docs/services.md` |
| `deploy/bbs/snippets/accounts.md` (2 rows) | → `docs/accounts.md` |
| `deploy/bbs/snippets/gatus.yaml` | → `stacks/gatus/gatus.yaml` |
| `deploy/bbs/snippets/glance.yml` | → `stacks/util/glance.yml` |
| `deploy/bbs/snippets/tests-default.nix.fragment` | → `tests/default.nix` |

**Deliberately absent:**

- **Secrets.** There is no `secrets.sops.json`, `secrets.example.env`, `env.nix`, test fixture, `secrets-gen` manifest entry or `secrets/shared.sops.json` entry, because the stack has no secrets:
  - The issuer, client id and JWKS URL are public.
  - A public client has no client secret, so BBS's "Add an OIDC client" recipe shrinks from six files to the blueprint. Rows 1–3 and 5–6 of the recipe all carry the client secret.
  - BBS's lints require this. A stack with a fixture must have an env file (`komodo-sync-coverage`), and a compose `env_file` with no secrets behind it aborts the stack.
- **The pin in `tests/lib/images.nix`.** `tests/update-images.sh` writes it after the image is published.
- **`nixos/stack-dirs.nix`.** `generate-stack-dirs.sh` writes it from the `generate-stack-dirs.py` entries.

## Values to confirm

| | Draft value | Notes |
|---|---|---|
| ✅ Port (confirmed 2026-12-01) | `10310` | The next free port in the Tracking block (10300–10309 are taken; nothing in BBS uses 10310–10349). Re-check `docs/services.md` on the day. |
| ✅ Hostname (confirmed 2026-12-01) | `tandem.svc.idanreed.com` | |
| ✅ Registry and image (confirmed 2026-12-01) | GHCR, `ghcr.io/idanreed/tandem-server:0.1.0` | BBS publishes its own images the same way: ratio-manager, caddy-cloudflare. The Forgejo registry is the alternative; nothing in BBS uses it yet. |
| ✅ GitHub repo (confirmed 2026-12-01) | `IdanReed/tandem` (Forgejo `idan/tandem` primary, GitHub its public push mirror) | Hosts the workflow. The image's `org.opencontainers.image.source` label names it. |
| ✅ Authentik names (confirmed 2026-12-01) | Application `tandem` (provider `tandem-mobile`, client id `tandem`); forward-auth provider `tandem` with application `tandem-dashboard` | This is Vaultwarden's layout. BBS's `deploy.md` rule would instead give the OIDC side the suffix (`tandem-sso`, issuer `/application/o/tandem-sso/`). That would change the issuer and client id the apps and the server are built with. |
| ✅ Redirect URI (confirmed 2026-12-01) | `com.idanreed.tandem:/oauth2redirect` | The scheme is the app id, `com.idanreed.tandem` (PLAN §1: the app is Tandem). |
| ✅ Group (confirmed 2026-12-01) | `tandem-users`: idan (declared). The partner is added by hand later | Deploy with idan alone. Adding the partner needs their Authentik username (step 6.3). If they have no account yet: `headscale-vps/invite.sh <username> <email>` first. |
| ✅ Token lifetimes (confirmed 2026-12-01) | Access 5 min; refresh 90 days, rotated on every refresh (`refresh_token_threshold: seconds=0`) | These are what dev-oidc issues, so production runs the refresh path the app tests exercise (`docs/dev-oidc.md`). A phone that hasn't synced for 90 days must sign in again. |
| ✅ Dashboard calendar (confirmed 2026-12-01) | `HABITS_TZ=America/Chicago`, `HABITS_FIRST_WEEKDAY=monday` | |
| ✅ `/healthz` outside forward auth (confirmed 2026-12-01) | yes | It answers `ok`, nothing more. It is what you curl through the tailnet to check the deploy. |
| ✅ Gatus probes (confirmed 2026-12-01) | 3: dashboard 302, API 401, service `/healthz` | Vaultwarden's split-route precedent. The API probe is the only one that notices if `/api/*` falls under forward auth. |
| ✅ Egress (confirmed 2026-12-01) | `deny`, allow `100.64.0.1:443` | `nixos/modules/egress.nix` is not imported by the services VM yet, so the file is inert until egress enforcement lands. The VPS's tailnet IP is the target because compose pins `auth.idanreed.com` there, as `ldap` and `docspace` do. |

**Values the app builds must match** (shells and core):

| | |
|---|---|
| Issuer | `https://auth.idanreed.com/application/o/tandem/` (trailing slash included) |
| JWKS | `https://auth.idanreed.com/application/o/tandem/jwks/` |
| Client id | `tandem` (public, no secret) |
| Redirect URI | `com.idanreed.tandem:/oauth2redirect` |
| Scopes | `openid profile email offline_access`. Without `offline_access`, no refresh token is issued. |
| PKCE | Always S256. Authentik verifies a challenge when one is sent but does not demand one. |
| Sync URL | `https://tandem.svc.idanreed.com/api/v1/sync`. Phones reach it through the tailnet (Tailscale app joined to Headscale). Signing in works anywhere. |

## Image prerequisites

Both are in `nix/server.nix`:

- **`habits-server` on `PATH`.** Compose's healthcheck is `['CMD', 'habits-server', 'healthcheck']`, as with ratio-manager. The binary is in the image's `contents` (`/bin/habits-server`) and `Env` sets `PATH=/bin`. Without them Docker cannot find the binary ("executable file not found in $PATH"), and the container never turns healthy.
- **The `org.opencontainers.image.source` label**, `https://github.com/IdanReed/tandem`, so the GHCR package links to its repository, as ratio-manager's does.

The binary keeps its crate name, `habits-server`, inside the `tandem-server` image, like the `HABITS_*` variables and `habits.db`.

Not needed, all verified:

- **nsswitch.conf.** The image's glibc reads `/etc/hosts` before DNS, so the `extra_hosts` pin works without it.
- **tzdata.** The tz database is compiled into the binary.
- **A CA bundle.** The webpki roots are compiled in.

## Runbook

The shell aliases (`nrs-vm`, `nrs-vps`) and `sopsedit` come from BBS's `nixos-de/home.nix`. Run the BBS commands from the BBS root.

### 1. Publish the image

From this repo, on a `main` that is green at T1:

```bash
# version = "0.1.0" in nix/server.nix is the image tag
git tag v0.1.0
git push github v0.1.0           # [CONFIRM] remote: GitHub directly, or the Forgejo push mirror
```

The `server-image` workflow (`.github/workflows/server-image.yml`) does four things:

1. Checks that the tag matches the image version.
2. Runs `checks.server-smoke`.
3. Builds `.#server-image`.
4. Pushes `ghcr.io/idanreed/tandem-server:0.1.0`. It refuses to overwrite an existing tag.

The run summary prints `…:0.1.0@sha256:…`.

The first push creates the GHCR package. Make it **public** (GitHub → Packages → `tandem-server` → Package settings → Change visibility). The services VM and `tests/update-images.sh` both pull anonymously. Then check:

```bash
nix run nixpkgs#skopeo -- inspect docker://ghcr.io/idanreed/tandem-server:0.1.0 | jq -r .Digest
```

### 2. Branch BBS and copy the files

```bash
cd ~/local/projects/server/BasicBastardSelfhosted
git switch main && git pull forgejo main
git switch -c tandem
D=~/local/projects/uhabits-clone/deploy/bbs
cp -r "$D/stacks/tandem" stacks/
cp "$D/headscale-vps/authentik/blueprints/custom/tandem-oidc.yaml" headscale-vps/authentik/blueprints/custom/
```

In `stacks/tandem/compose.yaml`, replace the digest placeholder comment with the digest from step 1.

### 3. Edit the shared files

Apply each snippet in `deploy/bbs/snippets/` to the file named in its `TARGET:` line, at its `WHERE:` anchor. Every anchor occurred exactly once in BBS when the drafts were checked as `habits`. Three of them place the entry alphabetically by name, and `tandem` sorts elsewhere: the Komodo stack block, the Gatus endpoints and `STACK_NOTES` in `generate-stack-dirs.py` (each marked [CONFIRM]). Find their neighbours on the day. The multi-hunk snippets (`authentik-forward-auth.yaml`, `authentik-headscale-oidc.yaml`, `generate-stack-dirs.py`, `accounts.md`) list each hunk's anchor separately.

Do not skip a `forward-auth.yaml` hunk:

- **Without hunk 2** (the outpost assignment), the outpost has no provider for the vhost, so every request to it 404s or redirect-loops.
- **Without hunk 3** (the `tandem-users` binding), every Authentik user reaches the dashboard.

### 4. Generate, pin, lint and test

```bash
./nixos/generate-stack-dirs.sh && git add nixos/stack-dirs.nix   # d /mnt/fast/tandem 0755 1000 1000
./tests/update-images.sh                                         # pins ghcr.io/idanreed/tandem-server:0.1.0
./tests/run.sh                                                   # structural lints
./tests/run.sh stack tandem                                      # boots the VM with the stack: healthy, loopback-only
./tests/run.sh authentik                                         # heavy: the blueprints apply
./tests/run.sh deploy-check
```

### 5. Commit

```bash
git add -A
git commit -m "feat(tandem): habit tracker sync server and dashboard"
git push forgejo tandem          # the branch, for review. Not main, so nothing deploys
```

### 6. VPS first: Authentik

Authentik has to know the new providers before the Caddy route imports `protected` and before the apps try to sign in. With the route first, the dashboard locks out.

```bash
nrs-vps
```

Check the result:

```bash
curl -s https://auth.idanreed.com/application/o/tandem/.well-known/openid-configuration | jq -r .issuer,.jwks_uri
# https://auth.idanreed.com/application/o/tandem/
# https://auth.idanreed.com/application/o/tandem/jwks/
```

Then in the Authentik admin UI:

1. **Applications:** `Tandem` (slug `tandem`, hidden from the library) and `Tandem` (slug `tandem-dashboard`) are both present, each bound to `tandem-users`.
2. **Directory → Groups → `tandem-users`:** `idan` is a member.
3. **Later, add the partner:** Users → Add existing user → their username (the deploy goes ahead without them). This is done once. No blueprint rewrites their groups, so it persists.

### 7. Services VM: switch, then push

```bash
nrs-vm                                   # lands the /mnt/fast/tandem tmpfiles rule; no secret changed
git switch main && git merge --ff-only tandem
git push forgejo main                    # Komodo's apply registers and deploys tandem; caddy, gatus and util pick up their files
```

The switch must come before the push. Without the tmpfiles rule, Docker creates `/mnt/fast/tandem` owned by root, and the container (uid 1000, no shell, no chown) cannot write to it. If that happens: run `nrs-vm`, then Komodo UI → tandem → Deploy.

### 8. Verify

On the services VM:

```bash
docker ps --filter name=tandem                          # Up … (healthy)
docker exec habits habits-server healthcheck && echo ok
ls -ln /mnt/fast/tandem                                 # habits.db owned by 1000 1000
```

From any device on the tailnet:

```bash
curl -sS https://tandem.svc.idanreed.com/healthz                            # ok
curl -s -o /dev/null -w '%{http_code}\n' https://tandem.svc.idanreed.com/   # 302 (to Authentik)
curl -sS -X POST https://tandem.svc.idanreed.com/api/v1/sync                # 401 {"error":"unauthorized",…}
```

Then:

1. **Browser:** open `https://tandem.svc.idanreed.com`. Sign in through Authentik; the dashboard renders.
2. **Phone** (Tailscale connected): sign in from the app, add or toggle a habit, sync. On the VM, `docker logs tandem` shows `fetched JWKS url=https://auth.idanreed.com/application/o/tandem/jwks/` once, then `sync sub=… pushed=…`. The habit appears on the dashboard.
3. **The partner's iPhone**, once they are in `tandem-users`: the same. A second `sync sub=` appears, and the dashboard lists both users.
4. **Monitoring:** Gatus shows the three `tandem` endpoints green, and Glance's Home page has the Tandem link.
5. **Backups:** after the next 02:45 run, or `sudo systemctl start backup-prepare` now, `/mnt/fast/_dumps/tandem.sqlite` exists.

## Releasing a new server version

1. Bump `version` in `nix/server.nix`, merge, wait for T1 green, then tag `v<version>` and push the tag (step 1).
2. Take a pre-upgrade copy of the database. Migrations are forward-only, and an older binary refuses a newer schema. `sqlite3` is on the backup unit's path, not the VM's, so let that unit make the copy:

   ```bash
   sudo systemctl start backup-prepare      # a fresh /mnt/fast/_dumps/tandem.sqlite
   sudo cp /mnt/fast/_dumps/tandem.sqlite /mnt/fast/_dumps/tandem-pre-<version>.sqlite
   ```

3. In BBS: update the tag in `stacks/tandem/compose.yaml` and the `docs/services.md` row, run `./tests/update-images.sh`, `./tests/run.sh` and `./tests/run.sh stack tandem`, then commit and `git push forgejo main`.

## Rollback

**A bad release.** Put the previous tag back in `stacks/tandem/compose.yaml` and `docs/services.md`, then run `./tests/update-images.sh` and `./tests/run.sh`, commit and push. If the bad release migrated the schema, the old binary will refuse the file and exit. Restore the pre-upgrade copy:

```bash
docker stop tandem
sudo cp /mnt/fast/_dumps/tandem-pre-<version>.sqlite /mnt/fast/tandem/habits.db
sudo rm -f /mnt/fast/tandem/habits.db-wal /mnt/fast/tandem/habits.db-shm
sudo chown 1000:1000 /mnt/fast/tandem/habits.db
# A new server id: every phone re-sends its whole state on its next sync.
docker run --rm --user 1000:1000 -v /mnt/fast/tandem:/data \
  "$(docker inspect -f '{{.Config.Image}}' tandem)" rotate-server-id
docker start tandem
```

Run `rotate-server-id` with the container's own image, which is the rolled-back release. A newer binary would migrate the restored file forward, and the old one would then refuse it. The command prints `server id <old> -> <new>`.

Restoring from the nightly `/mnt/fast/_dumps/tandem.sqlite` works the same way.

**What a restore costs: almost nothing.** The phones still hold the changes they synced after the copy was made. Each phone sees a new server id on its next sync (ADR 0004 Amendment 1, `docs/server.md` "Server identity") and then:
- keeps what the response carried;
- resets its sync cursor;
- sends its whole state;
- pulls everything back.

The server rotates the id by itself in two cases:
- the copy came from a running server, as the nightly dump and the pre-upgrade copy do: the server sees the file still marked as served when it starts;
- a phone's cursor is past the end of the restored log.

`rotate-server-id` covers a copy taken while the server was stopped. In that case, other phones may push enough to hide the gap before the phone with the lost changes syncs again.

After the restore:
- each phone's next sync takes two rounds and sends every habit and entry it has. Its pending count shows that, then drops to 0;
- the dashboard shows the changes the copy lacked once the phone that has them has synced. Open each phone once to hurry that;
- only one kind of change is lost for good: one synced after the copy by a phone that was then signed out, which wipes its local data.

**Stop it now, without git.** Komodo UI → tandem → Stop. The next push that touches the stack starts it again.

**Remove it.**

1. `git revert` the BBS commit. Delete mode is on, so removing the `[[stack]]` block makes `apply` run `compose down`.
2. Removing a blueprint file does not delete what it created in Authentik. Before the revert, set `state: absent` on the tandem entries (both providers, both applications, the bindings, the group) and run `nrs-vps` once. Alternatively, delete the objects in the UI afterwards.
3. Order: `nrs-vps`, `nrs-vm`, `git push forgejo main`.
4. `/mnt/fast/tandem` stays on disk, and in the backups, until you delete it.

## First-login safety

There is no first-login owner here. The server has no admin and no setup step. Each user is created on their first sync, keyed by the token's `sub`, with their own habits. The dashboard shows every user's habits to every viewer, so **who can sign in is the whole access decision.** It is made in these places:

1. **Reaching the server.** Caddy listens on the tailnet IP only. Invited users' devices reach the services VM's `:443` and nothing else (`headscale-vps/policy.hujson`). The container publishes on `127.0.0.1` only, so nothing reaches it except through Caddy.
2. **Getting a token.** The `tandem` application is bound to `tandem-users`. Authentik checks that binding at the authorize step, so any other Authentik user (every invitee has an account) is refused before a code is issued. The server accepts only tokens:
   - signed by this provider's key (RS256, against its JWKS),
   - whose `iss` is exactly `https://auth.idanreed.com/application/o/tandem/`,
   - and whose `aud` contains `tandem`.

   A token issued to any other Authentik application fails the issuer and audience checks.
3. **Opening the dashboard.**
   - **The forward-auth gate.** The `tandem-dashboard` application is bound to `tandem-users`, and Authentik's outpost refuses everyone else.
   - **The identity header.** The dashboard trusts `X-Authentik-Username`, so Caddy deletes every client-sent `X-Authentik-*` header at the site level and again on the bearer branch. On the protected branch, `forward_auth` sets it from the outpost's answer.
   - **No header, no page.** A request that reaches the server without the header gets `401` on every dashboard route.

**Removing someone.** Taking a user out of `tandem-users` stops new sign-ins and the dashboard. It does **not** stop a phone that already holds a refresh token: Authentik's refresh grant does not re-check the application binding. To cut access immediately, also deactivate the user in Authentik, which deletes all their tokens, or delete their `tandem` refresh tokens in the admin UI. Their synced data stays in `habits.db` under their `sub`.

**Rebuilding Authentik.** A rebuilt Authentik database issues new `sub`s (`hashed_user_id` hashes the user's database id with the instance's secret key). The next sync then creates a new, empty server user for each person. Since ADR 0004 Amendment 1, the phones notice their cursor is past the new user's empty log and re-send their whole state, so no data is lost. The old user rows stay behind as orphans, and the dashboard would list each person twice. It's best to fix this by hand before the phones sync: set each old row's `users.sub` to that person's new `sub`, which is the user's `uid` in Authentik's API (`/api/v3/core/users/`). If the phones have already synced, delete the orphaned user rows (and their `changes`) instead.

## How the drafts were checked

All checks ran locally, without touching BBS:

- **Compose.** `docker compose -f deploy/bbs/stacks/tandem/compose.yaml config` parses. No env file is needed; the compose file has no `env_file` or interpolation.
- **Container run.** The compose file ran unchanged except for the data dir, the port and the issuer (an override file). It used `dev-oidc` in a second container, reached as `auth.idanreed.com` through the same `extra_hosts` pin:
  - healthy;
  - `/healthz` 200 `ok`;
  - `docker exec … habits-server healthcheck` exits 0;
  - an anonymous POST to `/api/v1/sync` gets 401 JSON, and a GET gets 405;
  - a signed sync gets 200 after fetching the JWKS through the pin;
  - the dashboard gets 401 without the header and 200 with it.

  This was with the image prerequisites applied in a scratch build. With today's image the healthcheck cannot exec.
- **Caddy.** The whole BBS Caddyfile with the snippet applied passes `caddy validate` and `caddy adapt` (nixpkgs Caddy 2.11.9, DNS-01 swapped for `tls internal`). The snippet also ran behind a stub outpost:
  - a forged `X-Authentik-Username` never reaches the app;
  - `/`, `/static/*`, dot-segment paths and the outpost callback get forward auth;
  - `/api/*` (in any case) and `/healthz` pass through to the bearer check.
- **Blueprints.** Checked entry by entry against the schema shipped in `ghcr.io/goauthentik/server:2026.8.5`:
  - `tandem-oidc.yaml` and `forward-auth.yaml` (snippets applied) have no findings.
  - `headscale-oidc.yaml` (snippets applied) has only the existing TOTP `digits: 6` finding, which unmodified BBS has too.

  The field names, the `offline_access` mapping, `meta_hide` and the token rules above were read from that image's source.
- **BBS lints.** With every snippet applied to a scratch copy of BBS, all 21 structural lints pass (`nix-build tests -A checks.lints`), including:
  - `auth-coverage-required` (AS-5) and `forward-auth-coverage`;
  - `komodo-sync-coverage` and `backup-coverage`;
  - `gatus-target-coverage`, `overview-sync` and `stack-dirs-generated`;
  - `image-pins`. That one needs the image pin, which a placeholder entry stood in for.
