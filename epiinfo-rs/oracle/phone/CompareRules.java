// Does ODK's form engine (JavaRosa, the one inside ODK Collect) work out the
// same as Sieben? Reads the form and the answers written by the test
// every_common_rule_goes_to_the_phone, fills them in, and compares.
//
//   mkdir /tmp/phone-out
//   EPI_PHONE_OUT=/tmp/phone-out cargo test -p enter phone
//   java -cp ODK-Validate-v2.0.0.jar oracle/phone/CompareRules.java /tmp/phone-out

import java.nio.file.*;
import java.util.*;
import org.javarosa.core.model.FormDef;
import org.javarosa.core.model.data.*;
import org.javarosa.core.model.instance.*;
import org.javarosa.model.xform.XFormsModule;
import org.javarosa.xform.util.XFormUtils;

public class CompareRules {
	static final int QUESTIONS = 10;

	public static void main(String[] args) throws Exception {
		new XFormsModule().registerModule();
		Path dir = Path.of(args[0]);
		Map<String, String> said = new HashMap<>();
		for (String line : Files.readAllLines(dir.resolve("rules-said.txt"))) {
			String[] two = line.split("\\|", 2);
			said.put(two[0], two[1]);
		}
		int same = 0, different = 0;
		for (String line : Files.readAllLines(dir.resolve("rules.txt"))) {
			String[] want = line.split("\\|", -1);
			FormDef form = XFormUtils.getFormFromFormXml(dir.resolve("rules.xml").toString(), null);
			form.initialize(true, new InstanceInitializationFactory());
			TreeElement data = form.getMainInstance().getRoot();
			for (int i = 0; i < QUESTIONS; i++) {
				TreeElement at = data.getChildAt(i);
				if (want[i].isEmpty()) continue;
				form.setValue(answer(form, at, want[i]), at.getRef(), true);
			}
			for (int i = QUESTIONS; i < want.length; i++) {
				TreeElement at = data.getChildAt(i);
				String got = at.getValue() == null ? "" : at.getValue().uncast().getString();
				if (equal(want[i], got)) { same++; continue; }
				different++;
				System.out.println(said.get(at.getName()) + "\n   Sieben \"" + want[i]
					+ "\"  phone \"" + got + "\"   answers " + line.split("\\|", 11).length
					+ " " + String.join("|", Arrays.copyOf(want, QUESTIONS)));
			}
		}
		System.out.println(same + " the same, " + different + " different");
		System.exit(different == 0 && same > 0 ? 0 : 1);
	}

	/** The answer as the phone would store it for this question. */
	static IAnswerData answer(FormDef form, TreeElement at, String text) {
		int type = at.getDataType();
		if (at.getName().equals("O")) {
			text = List.of("Low", "Mid one", "High").get(Integer.parseInt(text));
		}
		if (at.getName().equals("When")) text = text.replace(' ', 'T');
		IAnswerData kind = AnswerDataFactory.templateByDataType(type);
		return kind.cast(new UncastData(text));
	}

	static boolean equal(String a, String b) {
		if (a.equals(b)) return true;
		try {
			return Math.abs(Double.parseDouble(a) - Double.parseDouble(b)) < 1.1e-6; // both round to 6 decimals
		} catch (NumberFormatException e) {
			return false;
		}
	}
}
