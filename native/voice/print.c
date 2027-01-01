#include "print.h"
#include <math.h>
#include <string.h>

enum { FRAME = 400, HOP = 1280, BANDS = OPENFALL_VOICE_BANDS };

int openfall_voice_features(const int16_t *samples, int count, float *out) {
    static const int edge[] = {3, 6, 9, 14, 21, 31, 44, 64, 100};
    float window[FRAME], coeff[100], frame[FRAME];
    int frames = 0;
    memset(out, 0, BANDS * sizeof(float));
    if (count > 128000) { samples += count - 128000; count = 128000; }
    for (int i = 0; i < FRAME; ++i) window[i] = .5f - .5f * cosf(6.2831853f * i / (FRAME - 1));
    for (int k = edge[0]; k < edge[BANDS]; ++k) coeff[k] = 2 * cosf(6.2831853f * k / FRAME);
    for (int at = 0; at + FRAME <= count; at += HOP) {
        float energy = 0;
        for (int i = 0; i < FRAME; ++i) {
            float high = (float)samples[at + i] - (i ? .94f * samples[at + i - 1] : 0);
            frame[i] = high * window[i];
            energy += frame[i] * frame[i];
        }
        if (energy < FRAME * 35.f * 35.f) continue;
        float power[BANDS], total = 0;
        for (int b = 0; b < BANDS; ++b) {
            float sum = 0;
            for (int k = edge[b]; k < edge[b + 1]; ++k) {
                float prev = 0, older = 0;
                for (int i = 0; i < FRAME; ++i) {
                    float next = frame[i] + coeff[k] * prev - older;
                    older = prev;
                    prev = next;
                }
                sum += fmaxf(0, prev * prev + older * older - coeff[k] * prev * older);
            }
            power[b] = sqrtf(sum);
            total += power[b];
        }
        if (total <= 0) continue;
        for (int b = 0; b < BANDS; ++b) out[b] += power[b] / total;
        ++frames;
    }
    if (frames) for (int b = 0; b < BANDS; ++b) out[b] /= frames;
    return frames;
}

static float distance(const float *a, const float *b) {
    float sum = 0;
    for (int i = 0; i < BANDS; ++i) sum += fabsf(a[i] - b[i]);
    return sum * .5f;
}

static float variation(const float *profile, int count) {
    float spread = 0;
    for (int i = 1; i < count; ++i)
        for (int j = 0; j < i; ++j)
            spread = fmaxf(spread, distance(profile + i * BANDS, profile + j * BANDS));
    return spread;
}

int openfall_voice_consistent(const float *profile, int count) {
    return count >= 1 && count <= 3 && variation(profile, count) <= .42f;
}

int openfall_voice_compare(const float *profile, const float *features, int frames) {
    if (frames < 7) return 0;
    float nearest = 1;
    for (int i = 0; i < 3; ++i) nearest = fminf(nearest, distance(profile + i * BANDS, features));
    if (nearest <= .12f) return 1;
    if (nearest >= fmaxf(.32f, variation(profile, 3) + .16f)) return -1;
    return 0;
}
