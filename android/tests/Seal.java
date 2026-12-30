import java.nio.file.*;
import java.security.*;
import java.security.spec.PKCS8EncodedKeySpec;
import java.util.*;

// Signs a made-up update for the emulator test, as the release does with openssl.
// key <file>: makes the key once and prints its public half. sign <file> <tag> <apk>: the list, then its seal.
class Seal {
    static String hex(byte[] b, int from) { return HexFormat.of().formatHex(b,from,b.length); }
    public static void main(String[] a) throws Exception {
        Path key = Path.of(a[1]), open = Path.of(a[1] + ".pub");
        if (a[0].equals("key")) {
            if (!Files.exists(key) || !Files.exists(open)) {
                KeyPair pair = KeyPairGenerator.getInstance("Ed25519").generateKeyPair();
                Files.write(key,pair.getPrivate().getEncoded());
                Files.writeString(open,hex(pair.getPublic().getEncoded(),12));
            }
            System.out.println(Files.readString(open));
            return;
        }
        byte[] sum = MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(Path.of(a[3])));
        String list = a[2] + "\n" + hex(sum,0) + "  Openfall-Android.apk\n";
        Signature s = Signature.getInstance("Ed25519");
        s.initSign(KeyFactory.getInstance("Ed25519").generatePrivate(new PKCS8EncodedKeySpec(Files.readAllBytes(key))));
        s.update(list.getBytes("UTF-8"));
        System.out.println(HexFormat.of().formatHex(list.getBytes("UTF-8")) + " " + hex(s.sign(),0));
    }
}
