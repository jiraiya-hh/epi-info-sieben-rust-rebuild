// CDC compatibility oracle for encrypted Epi Info 7 data packages.
// XML layout: Epi.ImportExport/ProjectPackagers/XmlDataPackager.cs:430-675,
// 683-1025. Crypto: Epi.Core/Configuration_Static.cs:1449-1546, 1658-1772.
// Streams replace CDC's temporary files so plaintext stays in memory.
using System.Globalization;
using System.IO.Compression;
using System.Security.Cryptography;
using System.Text;
using System.Xml;

if (args.Length < 2)
{
    Console.Error.WriteLine("Use: fixtures DIRECTORY, or dump PACKAGE PASSWORD [SALT IV ITERATIONS]");
    return 2;
}
try
{
    if (args[0] == "fixtures")
    {
        Directory.CreateDirectory(args[1]);
        WriteFixture(args[1], "default.edp7", "synthetic-password", "", "", 4);
        WriteFixture(args[1], "custom.edp7", "custom-password",
            "0123456789abcdef0123456789abcdef", "abcdef0123456789", 7);
        return 0;
    }
    if (args[0] == "dump" && args.Length >= 3)
    {
        string salt = args.Length > 3 ? args[3] : "";
        string iv = args.Length > 4 ? args[4] : "";
        int iterations = args.Length > 5 ? int.Parse(args[5]) : 4;
        byte[] encrypted = File.ReadAllBytes(args[1]);
        byte[] compressed = CdcCrypto.DecryptFile(encrypted, args[2], iv, salt, iterations);
        Console.Write(CdcCrypto.Decompress(compressed));
        return 0;
    }
    Console.Error.WriteLine("Unknown arguments.");
    return 2;
}
catch (Exception ex)
{
    Console.Error.WriteLine(ex.Message);
    return 1;
}

static void WriteFixture(string directory, string name, string password,
    string salt, string iv, int iterations)
{
    byte[] compressed = CdcCrypto.Compress(SyntheticPackage.Build());
    byte[] encrypted = CdcCrypto.EncryptFile(compressed, password, iv, salt, iterations);
    File.WriteAllBytes(Path.Combine(directory, name), encrypted);
}

static class CdcCrypto
{
    const string DefaultSalt = "JrudNkxXEzUj3Ij9KhHfzlZyonwVW45b";
    const string DefaultIv = ":!0wn4f#;FHy>Yi;";

    public static byte[] Compress(string text)
    {
        using var output = new MemoryStream();
        using (var gzip = new GZipStream(output, CompressionMode.Compress, true))
        {
            gzip.Write(Encoding.UTF8.GetBytes(text));
        }
        return output.ToArray();
    }

    public static string Decompress(byte[] input)
    {
        using var source = new MemoryStream(input);
        using var gzip = new GZipStream(source, CompressionMode.Decompress);
        using var reader = new StreamReader(gzip, Encoding.UTF8);
        return reader.ReadToEnd();
    }

    public static byte[] EncryptFile(byte[] input, string password,
        string customInitVector = "", string customSalt = "", int iterations = 4)
    {
        using var aes = Aes(password, customInitVector, customSalt, iterations);
        using var output = new MemoryStream();
        using (var crypto = new CryptoStream(output, aes.CreateEncryptor(),
            CryptoStreamMode.Write))
        {
            // CDC Configuration_Static.cs:1532 reads Length - 1: the last gzip
            // byte is deliberately omitted before encryption for compatibility.
            crypto.Write(input, 0, input.Length - 1);
        }
        return output.ToArray();
    }

    public static byte[] DecryptFile(byte[] input, string password,
        string customInitVector = "", string customSalt = "", int iterations = 4)
    {
        using var aes = Aes(password, customInitVector, customSalt, iterations);
        using var source = new MemoryStream(input);
        using var crypto = new CryptoStream(source, aes.CreateDecryptor(),
            CryptoStreamMode.Read);
        using var output = new MemoryStream();
        crypto.CopyTo(output);
        return output.ToArray();
    }

    static RijndaelManaged Aes(string password, string customInitVector,
        string customSalt, int iterations)
    {
        string salt = customSalt.Length == 32 ? customSalt : DefaultSalt;
        string iv = customInitVector.Length == 16 ? customInitVector : DefaultIv;
        using var key = new Rfc2898DeriveBytes(password, Encoding.ASCII.GetBytes(salt),
            iterations, HashAlgorithmName.SHA1);
        return new RijndaelManaged
        {
            Padding = PaddingMode.PKCS7,
            KeySize = 256,
            Mode = CipherMode.CBC,
            Key = key.GetBytes(32),
            IV = Encoding.ASCII.GetBytes(iv),
            BlockSize = 128
        };
    }
}

static class SyntheticPackage
{
    public static string Build()
    {
        using var output = new MemoryStream();
        var settings = new XmlWriterSettings
        {
            Encoding = new UTF8Encoding(false),
            Indent = false
        };
        using (var xml = XmlWriter.Create(output, settings))
        {
            xml.WriteStartDocument();
            xml.WriteStartElement("DataPackage");
            Attributes(xml, "Version", "7.2.0.0", "Created", "2026-01-01T00:00:00",
                "Name", "Synthetic", "Id", "99999999-9999-9999-9999-999999999999");
            WriteForm(xml);
            xml.WriteEndElement();
            xml.WriteEndDocument();
        }
        return Encoding.UTF8.GetString(output.ToArray());
    }

    static void WriteForm(XmlWriter xml)
    {
        xml.WriteStartElement("Form");
        Attributes(xml, "Name", "Cases", "Pages", "1", "IsRelatedForm", "False");
        xml.WriteStartElement("FieldMetadata");
        FieldInfo(xml, "CaseText", "Text");
        FieldInfo(xml, "CaseNumber", "Number");
        FieldInfo(xml, "CaseDate", "Date");
        FieldInfo(xml, "CaseYesNo", "YesNo");
        xml.WriteEndElement();
        xml.WriteStartElement("Data");
        Record(xml, "11111111-1111-1111-1111-111111111111", "Alpha", 12.5,
            new DateTime(2026, 1, 2), 1);
        Record(xml, "22222222-2222-2222-2222-222222222222", "Beta", 0,
            new DateTime(2026, 2, 3), 0);
        Record(xml, "33333333-3333-3333-3333-333333333333", "Gamma", -7.25,
            new DateTime(2026, 3, 4), 1);
        WriteGrid(xml);
        xml.WriteEndElement();
        xml.WriteEndElement();
    }

    static void FieldInfo(XmlWriter xml, string name, string type)
    {
        xml.WriteStartElement("FieldInfo");
        Attributes(xml, "Name", name, "FieldType", type, "Page", "1");
        xml.WriteEndElement();
    }

    static void Record(XmlWriter xml, string id, string text, double number,
        DateTime date, int yesNo)
    {
        xml.WriteStartElement("Record");
        Attributes(xml, "Id", id, "RecStatus", "1");
        Value(xml, "Field", "CaseText", text);
        Value(xml, "Field", "CaseNumber", number.ToString(CultureInfo.InvariantCulture));
        Value(xml, "Field", "CaseDate", date.Ticks.ToString());
        Value(xml, "Field", "CaseYesNo", yesNo.ToString());
        xml.WriteEndElement();
    }

    static void WriteGrid(XmlWriter xml)
    {
        xml.WriteStartElement("Grid");
        Attributes(xml, "Name", "Items", "Columns", "6", "ParentForm", "Cases");
        xml.WriteStartElement("GridMetadata");
        GridInfo(xml, "Dose", "Number");
        GridInfo(xml, "Note", "Text");
        xml.WriteEndElement();
        xml.WriteStartElement("GridData");
        GridRecord(xml, "44444444-4444-4444-4444-444444444444",
            "55555555-5555-5555-5555-555555555555",
            "11111111-1111-1111-1111-111111111111", "2.5", "Grid A");
        GridRecord(xml, "66666666-6666-6666-6666-666666666666",
            "77777777-7777-7777-7777-777777777777",
            "22222222-2222-2222-2222-222222222222", "4", "Grid B");
        xml.WriteEndElement();
        xml.WriteEndElement();
    }

    static void GridInfo(XmlWriter xml, string name, string type)
    {
        xml.WriteStartElement("GridFieldInfo");
        Attributes(xml, "Name", name, "FieldType", type);
        xml.WriteEndElement();
    }

    static void GridRecord(XmlWriter xml, string id, string rowId,
        string parent, string dose, string note)
    {
        xml.WriteStartElement("Record");
        Attributes(xml, "Id", id, "FKEY", parent, "UniqueRowId", rowId);
        Value(xml, "GridColumn", "Dose", dose);
        Value(xml, "GridColumn", "Note", note);
        xml.WriteEndElement();
    }

    static void Value(XmlWriter xml, string element, string name, string value)
    {
        xml.WriteStartElement(element);
        xml.WriteAttributeString("Name", name);
        xml.WriteString(value);
        xml.WriteEndElement();
    }

    static void Attributes(XmlWriter xml, params string[] values)
    {
        for (int i = 0; i < values.Length; i += 2)
        {
            xml.WriteAttributeString(values[i], values[i + 1]);
        }
    }
}
