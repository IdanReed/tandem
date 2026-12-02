# TARGET: nixos/generate-stack-dirs.py
#
# Two hunks. Then run ./nixos/generate-stack-dirs.sh and `git add
# nixos/stack-dirs.nix`: it adds `d /mnt/fast/tandem 0755 1000 1000 -`, which
# nrs-vm lands before the first deploy (docker would otherwise create the bind
# source root-owned and the container could not write).

# ---------------------------------------------------------------------------
# HUNK 1 — WHERE: STACK_NOTES, where "tandem" sorts. [CONFIRM] the
# neighbours on the day: checked as "habits" (after "grist", before "immich")
# before the rename.
# ---------------------------------------------------------------------------

    "tandem": """\
1000:1000, and the image cannot heal a wrong owner: it runs as
`user: 1000:1000` with no shell, no root entrypoint and no chown, so the
first write to a root-owned /data exits the container. One directory holds
habits.db (SQLite, WAL), the whole state, dumped by backup-prepare.sh.""",

# ---------------------------------------------------------------------------
# HUNK 2 — WHERE: DIR_NOTES, after the wealthfolio entry, before
# "# --- app uids".
# ---------------------------------------------------------------------------

    # --- tandem --------------------------------------------------------
    "/mnt/fast/tandem": {"owner": ("1000", "1000")},
