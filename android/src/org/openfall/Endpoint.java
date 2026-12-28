package org.openfall;

final class Endpoint {
    static java.net.HttpURLConnection open() throws java.io.IOException {
        return (javax.net.ssl.HttpsURLConnection)new java.net.URL("https://api.openai.com/v1/chat/completions").openConnection();
    }
    static boolean preview() { return false; }
}
