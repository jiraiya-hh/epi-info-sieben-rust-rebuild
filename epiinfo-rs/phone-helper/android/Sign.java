import com.android.apksig.ApkSigner;
import com.android.apksig.ApkVerifier;
import java.io.File;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.KeyStore;
import java.security.PrivateKey;
import java.security.cert.X509Certificate;
import java.util.List;

/** Signs an APK and checks the result: key, unsigned file, signed file. */
class Sign {
	public static void main(String[] args) throws Exception {
		char[] word = Files.readString(Path.of(args[0] + ".password")).strip().toCharArray();
		KeyStore keys = KeyStore.getInstance(new File(args[0]), word);
		var signer = new ApkSigner.SignerConfig.Builder("link", (PrivateKey) keys.getKey("link", word),
			List.of((X509Certificate) keys.getCertificate("link"))).build();
		new ApkSigner.Builder(List.of(signer)).setInputApk(new File(args[1])).setOutputApk(new File(args[2]))
			.setMinSdkVersion(26).build().sign();
		var result = new ApkVerifier.Builder(new File(args[2])).setMinCheckedPlatformVersion(26).build().verify();
		if (!result.isVerified()) throw new IllegalStateException(result.getErrors().toString());
		System.out.println("Signature is good (v2 " + result.isVerifiedUsingV2Scheme() + ", v3 " + result.isVerifiedUsingV3Scheme() + ")");
	}
}
