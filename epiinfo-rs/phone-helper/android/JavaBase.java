import java.net.URI;
import java.nio.file.*;
import java.util.zip.*;

/** Writes the java.* classes of this JDK to a jar, for compiling only. */
class JavaBase {
	public static void main(String[] args) throws Exception {
		Path root = FileSystems.getFileSystem(URI.create("jrt:/")).getPath("/modules/java.base");
		try (var out = new ZipOutputStream(Files.newOutputStream(Path.of(args[0]))); var all = Files.walk(root.resolve("java"))) {
			for (Path file : (Iterable<Path>) all.filter(f -> f.toString().endsWith(".class"))::iterator) {
				out.putNextEntry(new ZipEntry(root.relativize(file).toString()));
				out.write(Files.readAllBytes(file));
			}
		}
	}
}
