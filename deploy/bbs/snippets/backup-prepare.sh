# TARGET: nixos/backup-prepare.sh
# WHERE:  with the other sqlite_backup lines, after the Wealthfolio line
#         (`sqlite_backup wealthfolio …`), before the Grist block.
#
# The backup-coverage lint checks that the path sits inside a bind mount a
# compose file declares (stacks/habits: /mnt/fast/habits). Copy from the line
# below to the end of the file.

# Habits: the sync server's whole state (both users' habits, entries and
# change log) in one SQLite file (WAL).
sqlite_backup habits         /mnt/fast/habits/habits.db
