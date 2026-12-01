<!--
TARGET: docs/accounts.md
Two rows; the doc that answers "who can sign in to what".
-->

<!-- ROW 1 — WHERE: the "What an invited user gets" table, after the
     "Actual" row. -->
| Habits | nothing until added to the `habits-users` group (Authentik → Directory → Groups → `habits-users` → Users → Add existing user). Then the phone app's sign-in and the dashboard both work; their habits sync to their own account, and the dashboard shows both members' habits |

<!-- ROW 2 — WHERE: the "How idan is admin in each service" table, after the
     "Wealthfolio" row. -->
| Habits | no admin role: the two users are peers, and idan is in `habits-users` (`headscale-oidc.yaml`) | yes | — |
