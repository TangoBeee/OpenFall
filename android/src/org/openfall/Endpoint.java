package org.openfall;

final class Endpoint {
    static java.net.HttpURLConnection open(String url) throws java.io.IOException {
        return (javax.net.ssl.HttpsURLConnection)new java.net.URL(url).openConnection();
    }
    static boolean preview() { return false; }
}
