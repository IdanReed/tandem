// C ABI of shells/ios/spike/rust-staticlib (S3 spike). Keep in sync with its src/lib.rs.
#ifndef HABITS_SPIKE_H
#define HABITS_SPIKE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

int32_t habits_spike_answer(void);
int32_t habits_spike_add(int32_t a, int32_t b);
// 42 from `SELECT 40 + 2` in bundled SQLite; -1 without the sqlite feature.
int32_t habits_spike_sqlite_answer(void);
// snprintf semantics: returns the full length, writes at most len-1 bytes + NUL.
size_t habits_spike_greeting(char *buf, size_t len);

#ifdef __cplusplus
}
#endif

#endif
