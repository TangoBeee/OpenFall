#ifndef OPENFALL_VOICE_PRINT_H
#define OPENFALL_VOICE_PRINT_H
#include <stdint.h>
#define OPENFALL_VOICE_BANDS 8
/* Mono PCM at 16 kHz. Returns the number of usable frames. */
int openfall_voice_features(const int16_t *samples, int count, float *out);
int openfall_voice_consistent(const float *profile, int count);
/* Returns 1 for a match, -1 for a strong mismatch, and 0 when unsure. */
int openfall_voice_compare(const float *profile, const float *features, int frames);
int openfall_record(const char *text, uint8_t *task);
#endif
