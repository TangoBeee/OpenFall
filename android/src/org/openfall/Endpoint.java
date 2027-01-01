package org.openfall;

final class Endpoint {
    static java.net.HttpURLConnection open(String url) throws java.io.IOException {
        return (javax.net.ssl.HttpsURLConnection)new java.net.URL(url).openConnection();
    }
    // Encrypted, and only with the service that this name belongs to.
    static java.net.Socket tunnel(String host) throws java.io.IOException {
        java.net.Socket plain = new java.net.Socket();
        try {
            plain.connect(new java.net.InetSocketAddress(host,443),10000);
            javax.net.ssl.SSLSocket safe = (javax.net.ssl.SSLSocket)
                ((javax.net.ssl.SSLSocketFactory)javax.net.ssl.SSLSocketFactory.getDefault()).createSocket(plain,host,443,true);
            javax.net.ssl.SSLParameters how = safe.getSSLParameters();
            how.setEndpointIdentificationAlgorithm("HTTPS");
            safe.setSSLParameters(how);
            safe.setSoTimeout(10000);
            safe.startHandshake();
            safe.setSoTimeout(0);
            return safe;
        } catch (java.io.IOException | RuntimeException failed) { plain.close(); throw failed; }
    }
    static boolean preview() { return false; }
    // Only a test brings its own sound.
    static java.io.InputStream microphone() throws java.io.IOException { return null; }
    static void browse(android.content.Context c, String url) {
        android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_VIEW,android.net.Uri.parse(url));
        if (!(c instanceof android.app.Activity)) i.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK);
        c.startActivity(i);
    }
}
