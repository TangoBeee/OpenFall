#include <jni.h>
#include "print.h"

JNIEXPORT jint JNICALL Java_org_openfall_VoicePrint_features(JNIEnv *env, jclass type, jshortArray pcm, jint count, jfloatArray bands) {
    (void)type;
    if (count < 0 || count > (*env)->GetArrayLength(env, pcm) || (*env)->GetArrayLength(env, bands) != OPENFALL_VOICE_BANDS) return 0;
    jshort *samples = (*env)->GetShortArrayElements(env, pcm, 0);
    if (!samples) return 0;
    float out[OPENFALL_VOICE_BANDS];
    int frames = openfall_voice_features(samples, count, out);
    (*env)->ReleaseShortArrayElements(env, pcm, samples, JNI_ABORT);
    (*env)->SetFloatArrayRegion(env, bands, 0, OPENFALL_VOICE_BANDS, out);
    return frames;
}

JNIEXPORT jint JNICALL Java_org_openfall_VoicePrint_compare(JNIEnv *env, jclass type, jfloatArray profile, jfloatArray bands, jint frames) {
    (void)type;
    if ((*env)->GetArrayLength(env, profile) != 3 * OPENFALL_VOICE_BANDS || (*env)->GetArrayLength(env, bands) != OPENFALL_VOICE_BANDS) return 0;
    float stored[3 * OPENFALL_VOICE_BANDS], sample[OPENFALL_VOICE_BANDS];
    (*env)->GetFloatArrayRegion(env, profile, 0, 3 * OPENFALL_VOICE_BANDS, stored);
    (*env)->GetFloatArrayRegion(env, bands, 0, OPENFALL_VOICE_BANDS, sample);
    return openfall_voice_compare(stored, sample, frames);
}

JNIEXPORT jboolean JNICALL Java_org_openfall_VoicePrint_consistent(JNIEnv *env, jclass type, jfloatArray profile, jint count) {
    (void)type;
    if (count < 1 || count > 3 || (*env)->GetArrayLength(env, profile) < count * OPENFALL_VOICE_BANDS) return JNI_FALSE;
    float stored[3 * OPENFALL_VOICE_BANDS];
    (*env)->GetFloatArrayRegion(env, profile, 0, count * OPENFALL_VOICE_BANDS, stored);
    return openfall_voice_consistent(stored, count) ? JNI_TRUE : JNI_FALSE;
}
