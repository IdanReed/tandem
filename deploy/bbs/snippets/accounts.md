<!--
TARGET: docs/accounts.md
Two rows; the doc that answers "who can sign in to what".
-->

<!-- ROW 1 — WHERE: the "What an invited user gets" table, after the
     "Actual" row. -->
| Tandem | nothing until added to the `tandem-users` group (Authentik → Directory → Groups → `tandem-users` → Users → Add existing user). Then the phone app's sign-in and the dashboard both work; their habits sync to their own account, and the dashboard shows both members' habits |

<!-- ROW 2 — WHERE: the "How idan is admin in each service" table, after the
     "Wealthfolio" row. -->
| Tandem | no admin role: the two users are peers, and idan is in `tandem-users` (`headscale-oidc.yaml`) | yes | — |
