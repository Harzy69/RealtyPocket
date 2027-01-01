// RealtyPocket - MIT License
using System;
using System.Collections;
using System.Collections.Generic;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using System.Diagnostics;
using System.IO.Compression;
using System.Xml;

namespace RealtyPocket {
public class GalleryImage { public string Kind {get;set;} public string Data {get;set;} }
public static class Gallery {
    public static List<GalleryImage> Images(Entry e){var images=e.Photos!=null?e.Photos.Where(x=>x!=null&&!String.IsNullOrEmpty(x.Data)).Select(x=>new GalleryImage{Kind=x.Kind??"Фото",Data=x.Data}).ToList():new List<GalleryImage>();if(images.Count==0&&!String.IsNullOrEmpty(e.Photo))images.Add(new GalleryImage{Kind="Фото",Data=e.Photo});return images;}
    public static bool Equal(List<GalleryImage> a,List<GalleryImage> b){return a.Count==b.Count&&a.Zip(b,(x,y)=>x.Kind==y.Kind&&x.Data==y.Data).All(x=>x);}
}
public class Entry {
    public string Id {get;set;} public string Title {get;set;} public string Link {get;set;}
    public string Complex {get;set;} public string Address {get;set;} public string Price {get;set;}
    public string Area {get;set;} public string Rooms {get;set;} public string Status {get;set;}
    public string Notes {get;set;} public string Description {get;set;} public string Photo {get;set;}
    public string Updated {get;set;} public List<GalleryImage> Photos {get;set;}
}
public static class Data {
    public static JavaScriptSerializer Json() { return new JavaScriptSerializer { MaxJsonLength = 100000000, RecursionLimit = 64 }; }
    public static List<Entry> Load(string path) {
        if (!File.Exists(path)) return new List<Entry>();
        var items = Json().Deserialize<List<Entry>>(File.ReadAllText(path, Encoding.UTF8));
        if (items == null || items.Any(x => x == null || String.IsNullOrEmpty(x.Id))) throw new InvalidDataException("Некорректная база.");
        return items;
    }
    public static void Save(string path, List<Entry> items) {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path)));
        string tmp = path + ".tmp";
        File.WriteAllText(tmp, Json().Serialize(items), new UTF8Encoding(false));
        if (File.Exists(path)) File.Replace(tmp,path,path+".bak"); else File.Move(tmp,path);
    }
    public static string Key(string value) {
        Uri u; if (!Uri.TryCreate(value,UriKind.Absolute,out u) || (u.Scheme!="https" && u.Scheme!="http") || !String.IsNullOrEmpty(u.UserInfo)) return "";
        return new UriBuilder(u){Fragment=""}.Uri.AbsoluteUri.TrimEnd('/');
    }
    public static bool Matches(Entry e,string query,string status) {
        if (status!="Все" && status!=e.Status) return false;
        string hay=String.Join(" ",new[]{e.Title,e.Complex,e.Address,e.Price,e.Area,e.Rooms,e.Link,e.Notes,e.Description});
        return query.Split(new[]{' '},StringSplitOptions.RemoveEmptyEntries).All(x=>hay.IndexOf(x,StringComparison.CurrentCultureIgnoreCase)>=0);
    }
}
public sealed class Filters {
    public string MinPrice="",MaxPrice="",MinArea="",MaxArea="",Rooms="Все",Complex="",Address="";
    public static decimal? Number(string value,bool price){
        if(String.IsNullOrWhiteSpace(value))return null;
        if(price && Regex.IsMatch(value,@"[$€]|USD|EUR",RegexOptions.IgnoreCase))return null;
        var m=Regex.Match(value,@"\d(?:[\d \u00A0\u202F]*\d)?(?:[.,]\d+)?");if(!m.Success)return null;
        decimal n;if(!Decimal.TryParse(Regex.Replace(m.Value,@"[\s\u00A0\u202F]","").Replace(',','.'),NumberStyles.AllowDecimalPoint,CultureInfo.InvariantCulture,out n))return null;
        if(price && Regex.IsMatch(value,@"млн|миллион",RegexOptions.IgnoreCase))n*=1000000;
        else if(price && Regex.IsMatch(value,@"тыс",RegexOptions.IgnoreCase))n*=1000;
        return n;
    }
    static bool Has(string value,string query){return String.IsNullOrWhiteSpace(query)||(value??"").IndexOf(query.Trim(),StringComparison.CurrentCultureIgnoreCase)>=0;}
    static bool InRange(string value,string min,string max,bool price){
        if(String.IsNullOrWhiteSpace(min)&&String.IsNullOrWhiteSpace(max))return true;
        var v=Number(value,price);var lo=Number(min,price);var hi=Number(max,price);
        return v.HasValue && (String.IsNullOrWhiteSpace(min)||lo.HasValue&&v.Value>=lo.Value) && (String.IsNullOrWhiteSpace(max)||hi.HasValue&&v.Value<=hi.Value);
    }
    static bool ValidRange(string min,string max,bool price){var a=Number(min,price);var b=Number(max,price);return (min.Trim()==""||a.HasValue)&&(max.Trim()==""||b.HasValue)&&(!a.HasValue||!b.HasValue||a<=b);}
    public bool Valid(){return ValidRange(MinPrice,MaxPrice,true)&&ValidRange(MinArea,MaxArea,false);}
    public bool Match(Entry e){
        if(!InRange(e.Price,MinPrice,MaxPrice,true)||!InRange(e.Area,MinArea,MaxArea,false)||!Has(e.Complex,Complex)||!Has(e.Address,Address))return false;
        if(Rooms=="Все")return true;var n=Number(e.Rooms,false);
        if(Rooms=="Студия")return (e.Rooms??"").IndexOf("студ",StringComparison.OrdinalIgnoreCase)>=0||n==0;
        if(Rooms=="5+")return n.HasValue&&n>=5;return n==Number(Rooms,false);
    }
}
public class ImportResult { public Entry Entry = new Entry(); public string ImageUrl; }
public static class Importer {
    static string Clean(string s) { return s==null ? "" : Regex.Replace(WebUtility.HtmlDecode(s),@"\s+"," ").Trim(); }
    static string SafeGet(Dictionary<string,object> d,string key) { object v; return d.TryGetValue(key,out v) && v!=null && !(v is IDictionary) && !(v is IList) ? Clean(Convert.ToString(v,CultureInfo.InvariantCulture)) : ""; }
    static string First(params string[] values) { return values.FirstOrDefault(x=>!String.IsNullOrWhiteSpace(x)) ?? ""; }
    static IEnumerable<Dictionary<string,object>> Objects(object o) {
        var d=o as Dictionary<string,object>;
        if(d!=null) { yield return d; foreach(var v in d.Values) foreach(var n in Objects(v)) yield return n; }
        else {var a=o as IEnumerable; if(a!=null && !(o is string)) foreach(var v in a) foreach(var n in Objects(v)) yield return n;}
    }
    static string Meta(Dictionary<string,string> m,string key){string v; return m.TryGetValue(key,out v)?v:"";}
    static string Image(object o) {
        if(o is string) return o as string;
        var d=o as Dictionary<string,object>;if(d!=null) return First(SafeGet(d,"contentUrl"),SafeGet(d,"url"));
        var a=o as IEnumerable;if(a!=null) foreach(var v in a){string s=Image(v);if(s!="")return s;}
        return "";
    }
    public static ImportResult Parse(string html,string url) {
        var m=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        foreach(Match tag in Regex.Matches(html,@"<meta\b[^>]*(?:>|\z)",RegexOptions.IgnoreCase)) {
            var a=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
            foreach(Match attr in Regex.Matches(tag.Value,@"([\w:-]+)\s*=\s*(?:""([^""]*)""|'([^']*)'|([^\s>]+))"))
                a[attr.Groups[1].Value]=Clean(attr.Groups[2].Success?attr.Groups[2].Value:attr.Groups[3].Success?attr.Groups[3].Value:attr.Groups[4].Value);
            string key=First(Meta(a,"property"),Meta(a,"name"),Meta(a,"itemprop"));string val=Meta(a,"content");if(key!="" && val!="" && !m.ContainsKey(key)) m[key]=val;
        }
        var result=new ImportResult(); var e=result.Entry;e.Link=url;
        e.Title=First(Meta(m,"og:title"),Meta(m,"twitter:title"),Clean(Regex.Match(html,@"<title\b[^>]*>([\s\S]*?)</title>",RegexOptions.IgnoreCase).Groups[1].Value));
        e.Description=First(Meta(m,"og:description"),Meta(m,"description"));
        e.Price=First(Meta(m,"product:price:amount"),Meta(m,"og:price:amount"),Meta(m,"price"));
        result.ImageUrl=First(Meta(m,"og:image"),Meta(m,"twitter:image"));
        foreach(Match script in Regex.Matches(html,@"<script\b[^>]*type\s*=\s*['""]application/ld\+json['""][^>]*>([\s\S]*?)</script>",RegexOptions.IgnoreCase)) {
            try {
                object tree=Data.Json().DeserializeObject(script.Groups[1].Value);
                var node=Objects(tree).FirstOrDefault(d=>IsProperty(d));
                if(node==null) continue;
                object v; e.Title=First(SafeGet(node,"name"),e.Title);e.Description=First(SafeGet(node,"description"),e.Description);
                e.Price=First(SafeGet(node,"price"),e.Price);
                if(node.TryGetValue("offers",out v)) {
                    var offer=Objects(v).FirstOrDefault(d=>!String.IsNullOrEmpty(SafeGet(d,"price")));
                    if(offer!=null) e.Price=First(SafeGet(offer,"price"),e.Price);
                }
                e.Rooms=First(SafeGet(node,"numberOfRooms"),SafeGet(node,"numberOfBedrooms"));
                if(node.TryGetValue("floorSize",out v)){var a=v as Dictionary<string,object>; if(a!=null)e.Area=SafeGet(a,"value"); else e.Area=Clean(Convert.ToString(v,CultureInfo.InvariantCulture));}
                if(node.TryGetValue("address",out v)){
                    var a=v as Dictionary<string,object>;
                    e.Address=a!=null?String.Join(", ",new[]{SafeGet(a,"addressLocality"),SafeGet(a,"streetAddress")}.Where(x=>x!="")):v as string;
                }
                if(node.TryGetValue("image",out v))result.ImageUrl=First(Image(v),result.ImageUrl);
                break;
            }catch(ArgumentException){} catch(InvalidOperationException){}
        }
        Uri resolved; if(Uri.TryCreate(new Uri(url),result.ImageUrl??"",out resolved) && !String.IsNullOrEmpty(result.ImageUrl) && Data.Key(resolved.AbsoluteUri)!="")result.ImageUrl=resolved.AbsoluteUri;else result.ImageUrl="";
        return result;
    }
    static bool IsProperty(Dictionary<string,object> d) {
        object value;if(!d.TryGetValue("@type",out value))return false;
        var list=value as IEnumerable;var types=value is string?new[]{(string)value}:list==null?new string[0]:list.Cast<object>().Select(x=>Convert.ToString(x)).ToArray();
        return types.Any(t=>new[]{"RealEstateListing","Apartment","House","SingleFamilyResidence","Accommodation","Residence","Product"}.Contains(t.Split('/').Last()));
    }
    static bool In(this string s,params string[] candidates){return candidates.Contains(s);}
    public static byte[] Download(string link,int max,out string contentType,out string finalUrl) {
        if(Data.Key(link)=="")throw new InvalidOperationException("Нужна ссылка HTTP или HTTPS.");
        ServicePointManager.SecurityProtocol=SecurityProtocolType.Tls12;var request=(HttpWebRequest)WebRequest.Create(link);request.UserAgent="RealtyPocket/2.0";request.Timeout=10000;request.ReadWriteTimeout=10000;request.AutomaticDecompression=DecompressionMethods.GZip|DecompressionMethods.Deflate;request.MaximumAutomaticRedirections=4;
        using(var response=(HttpWebResponse)request.GetResponse()){
            contentType=response.ContentType??"";finalUrl=response.ResponseUri.AbsoluteUri;
            if(response.ContentLength>max)throw new IOException("Слишком большой файл.");
            using(var stream=response.GetResponseStream()) using(var mem=new MemoryStream()){
                byte[] buf=new byte[8192];int count;var start=DateTime.UtcNow;
                while((count=stream.Read(buf,0,buf.Length))>0){if(mem.Length+count>max || (DateTime.UtcNow-start).TotalSeconds>15)throw new IOException("Превышен лимит загрузки.");mem.Write(buf,0,count);}
                return mem.ToArray();
            }
        }
    }
    public static ImportResult Fetch(string link) {
        string type,final;var bytes=Download(link,3*1024*1024,out type,out final);if(!type.Contains("html") && !type.Contains("text"))throw new IOException("Ссылка не ведёт на HTML-страницу.");
        Encoding enc=Encoding.UTF8;var match=Regex.Match(type,@"charset\s*=\s*([^;\s]+)",RegexOptions.IgnoreCase);if(match.Success)try{enc=Encoding.GetEncoding(match.Groups[1].Value.Trim('"','\''));}catch(ArgumentException){}
        var r=Parse(enc.GetString(bytes),final);r.Entry.Link=link;
        if(!String.IsNullOrEmpty(r.ImageUrl))try{string imageType,actual;var img=Download(r.ImageUrl,4*1024*1024,out imageType,out actual);if(imageType.StartsWith("image/"))r.Entry.Photo=Thumbnail(img);}catch(Exception){}
        return r;
    }
    public static ImportResult FromBrowser(string text) {
        const string prefix="RealtyPocket/2\n";
        if(String.IsNullOrEmpty(text)||!text.StartsWith(prefix,StringComparison.Ordinal)||text.Length>800000)throw new FormatException("Сначала скопируйте объект расширением RealtyPocket в браузере.");
        var payload=Data.Json().Deserialize<Dictionary<string,object>>(text.Substring(prefix.Length));
        string url=SafeGet(payload,"url");if(Data.Key(url)=="")throw new FormatException("В данных отсутствует ссылка объявления.");
        string html="";object raw;if(payload.TryGetValue("metadata",out raw))html=raw as string??"";
        var r=Parse(html,url);
        r.Entry.Title=First(r.Entry.Title,SafeGet(payload,"heading"),SafeGet(payload,"title"));
        r.Entry.Price=First(SafeGet(payload,"price"),r.Entry.Price);r.Entry.Address=First(r.Entry.Address,SafeGet(payload,"address"));
        r.Entry.Area=First(r.Entry.Area,SafeGet(payload,"area"));r.Entry.Rooms=First(r.Entry.Rooms,SafeGet(payload,"rooms"));r.Entry.Complex=SafeGet(payload,"complex");
        return r;
    }
    public static string Thumbnail(byte[] data,int maxWidth=800,int maxHeight=600){
        using(var mem=new MemoryStream(data))using(var img=ImageObject(mem)){
            if(img.Width>10000||img.Height>10000)throw new IOException("Слишком большое изображение.");
            float scale=Math.Min(1f,Math.Min((float)maxWidth/img.Width,(float)maxHeight/img.Height));
            using(var small=new Bitmap(Math.Max(1,(int)(img.Width*scale)),Math.Max(1,(int)(img.Height*scale))))
            using(var g=Graphics.FromImage(small))using(var output=new MemoryStream()){
                g.Clear(Color.White);g.InterpolationMode=System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;g.DrawImage(img,0,0,small.Width,small.Height);small.Save(output,System.Drawing.Imaging.ImageFormat.Jpeg);return Convert.ToBase64String(output.ToArray());
            }
        }
    }
    static System.Drawing.Image ImageObject(Stream s){return System.Drawing.Image.FromStream(s,true,true);}
}
public static class ExcelExport {
    const string Ns="http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    static void Add(ZipArchive zip,string name,string content){using(var w=new StreamWriter(zip.CreateEntry(name).Open(),new UTF8Encoding(false)))w.Write(content);}
    static void Cell(XmlWriter w,int row,int col,string text,decimal? number=null,bool heading=false){
        string addr=((char)('A'+col)).ToString()+row;w.WriteStartElement("c",Ns);w.WriteAttributeString("r",addr);if(heading)w.WriteAttributeString("s","1");
        if(number.HasValue){w.WriteElementString("v",Ns,number.Value.ToString(CultureInfo.InvariantCulture));}
        else {w.WriteAttributeString("t","inlineStr");w.WriteStartElement("is",Ns);w.WriteStartElement("t",Ns);w.WriteAttributeString("xml","space",null,"preserve");
            var safe=Regex.Replace(text??"",@"[\x00-\x08\x0B\x0C\x0E-\x1F\uFFFE\uFFFF]","");if(safe.Length>32760)safe=safe.Substring(0,32760);w.WriteString(safe);w.WriteEndElement();w.WriteEndElement();}
        w.WriteEndElement();
    }
    public static void Write(string file,IList<Entry> list){
        string temp=file+".tmp-"+Guid.NewGuid().ToString("N");try{
        using(var stream=new FileStream(temp,FileMode.CreateNew,FileAccess.Write))
        using(var z=new ZipArchive(stream,ZipArchiveMode.Create)){
            Add(z,"[Content_Types].xml",@"<?xml version=""1.0"" encoding=""UTF-8""?><Types xmlns=""http://schemas.openxmlformats.org/package/2006/content-types""><Default Extension=""rels"" ContentType=""application/vnd.openxmlformats-package.relationships+xml""/><Default Extension=""xml"" ContentType=""application/xml""/><Override PartName=""/xl/workbook.xml"" ContentType=""application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml""/><Override PartName=""/xl/worksheets/sheet1.xml"" ContentType=""application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml""/><Override PartName=""/xl/styles.xml"" ContentType=""application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml""/></Types>");
            Add(z,"_rels/.rels",@"<?xml version=""1.0"" encoding=""UTF-8""?><Relationships xmlns=""http://schemas.openxmlformats.org/package/2006/relationships""><Relationship Id=""rId1"" Type=""http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"" Target=""xl/workbook.xml""/></Relationships>");
            Add(z,"xl/workbook.xml",@"<?xml version=""1.0"" encoding=""UTF-8""?><workbook xmlns=""http://schemas.openxmlformats.org/spreadsheetml/2006/main"" xmlns:r=""http://schemas.openxmlformats.org/officeDocument/2006/relationships""><sheets><sheet name=""Объекты"" sheetId=""1"" r:id=""rId1""/></sheets></workbook>");
            Add(z,"xl/_rels/workbook.xml.rels",@"<?xml version=""1.0"" encoding=""UTF-8""?><Relationships xmlns=""http://schemas.openxmlformats.org/package/2006/relationships""><Relationship Id=""rId1"" Type=""http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet"" Target=""worksheets/sheet1.xml""/><Relationship Id=""rId2"" Type=""http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles"" Target=""styles.xml""/></Relationships>");
            Add(z,"xl/styles.xml",@"<?xml version=""1.0"" encoding=""UTF-8""?><styleSheet xmlns=""http://schemas.openxmlformats.org/spreadsheetml/2006/main""><fonts count=""2""><font><sz val=""11""/><name val=""Calibri""/></font><font><b/><color rgb=""FFFFFFFF""/><sz val=""11""/><name val=""Calibri""/></font></fonts><fills count=""3""><fill><patternFill patternType=""none""/></fill><fill><patternFill patternType=""gray125""/></fill><fill><patternFill patternType=""solid""><fgColor rgb=""FF007B75""/><bgColor indexed=""64""/></patternFill></fill></fills><borders count=""1""><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=""1""><xf numFmtId=""0"" fontId=""0"" fillId=""0"" borderId=""0""/></cellStyleXfs><cellXfs count=""2""><xf numFmtId=""0"" fontId=""0"" fillId=""0"" borderId=""0"" xfId=""0""/><xf numFmtId=""0"" fontId=""1"" fillId=""2"" borderId=""0"" xfId=""0"" applyFont=""1"" applyFill=""1""/></cellXfs><cellStyles count=""1""><cellStyle name=""Normal"" xfId=""0"" builtinId=""0""/></cellStyles></styleSheet>");
            using(var sheet=z.CreateEntry("xl/worksheets/sheet1.xml").Open())using(var w=XmlWriter.Create(sheet,new XmlWriterSettings{Encoding=new UTF8Encoding(false),Indent=false})){
                w.WriteStartDocument();w.WriteStartElement("worksheet",Ns);
                w.WriteStartElement("sheetViews",Ns);w.WriteStartElement("sheetView",Ns);w.WriteAttributeString("workbookViewId","0");w.WriteStartElement("pane",Ns);w.WriteAttributeString("ySplit","1");w.WriteAttributeString("topLeftCell","A2");w.WriteAttributeString("activePane","bottomLeft");w.WriteAttributeString("state","frozen");w.WriteEndElement();w.WriteEndElement();w.WriteEndElement();
                w.WriteStartElement("cols",Ns);int[] widths={32,27,42,24,18,20,18,12,17,50,45,45,16,24};for(int c=0;c<widths.Length;c++){w.WriteStartElement("col",Ns);w.WriteAttributeString("min",(c+1).ToString());w.WriteAttributeString("max",(c+1).ToString());w.WriteAttributeString("width",widths[c].ToString());w.WriteAttributeString("customWidth","1");w.WriteEndElement();}w.WriteEndElement();
                w.WriteStartElement("sheetData",Ns);w.WriteStartElement("row",Ns);w.WriteAttributeString("r","1");string[] headers={"Объект","ЖК","Адрес","Цена (исходная)","Цена ₽ (число)","Площадь (исходная)","Площадь м² (число)","Комнаты","Статус","Ссылка","Заметки","Описание","Изображений","Обновлено"};
                for(int c=0;c<headers.Length;c++)Cell(w,1,c,headers[c],null,true);w.WriteEndElement();
                for(int i=0;i<list.Count;i++){int row=i+2;var x=list[i];w.WriteStartElement("row",Ns);w.WriteAttributeString("r",row.ToString());string[] values={x.Title,x.Complex,x.Address,x.Price,"",x.Area,"",x.Rooms,x.Status,x.Link,x.Notes,x.Description,"",x.Updated};for(int c=0;c<values.Length;c++){decimal? n=c==4?Filters.Number(x.Price,true):c==6?Filters.Number(x.Area,false):c==12?(decimal?)Gallery.Images(x).Count:null;Cell(w,row,c,values[c],n);}w.WriteEndElement();}
                w.WriteEndElement();w.WriteStartElement("autoFilter",Ns);w.WriteAttributeString("ref","A1:N"+(list.Count+1));w.WriteEndElement();w.WriteEndElement();w.WriteEndDocument();
            }
        }
        if(File.Exists(file))File.Replace(temp,file,null);else File.Move(temp,file);
        }finally{if(File.Exists(temp))File.Delete(temp);}
    }
}
static class LabelStyle {public static void Foreground(this Label l){l.ForeColor=Color.FromArgb(33,88,84);l.AutoEllipsis=false;l.Padding=new Padding(4);}}
static class Program {
    [STAThread] static int Main(string[] args) {
        Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
        if(args.Length>0&&args[0]=="--self-test")return SelfTest();
        if(args.Length==2&&args[0]=="--check-link"){try{var r=Importer.Fetch(args[1]);File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"IMPORT-RESULT.txt"),"Title: "+(!String.IsNullOrEmpty(r.Entry.Title))+"; description: "+(!String.IsNullOrEmpty(r.Entry.Description))+"; price: "+(!String.IsNullOrEmpty(r.Entry.Price))+"; photo: "+(!String.IsNullOrEmpty(r.Entry.Photo)),Encoding.UTF8);return 0;}catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"IMPORT-RESULT.txt"),ex.Message,Encoding.UTF8);return 1;}}
        string path=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"RealtyPocket","catalog.json");
        try{bool created;using(var mutex=new System.Threading.Mutex(true,"Local\\RealtyPocket-Catalog",out created)){if(!created){MessageBox.Show("Каталог уже открыт.","RealtyPocket");return 0;}Application.Run(new MainForm(path));return 0;}}catch(Exception ex){MessageBox.Show("Не удалось открыть каталог. База не изменена.\n"+ex.Message,"RealtyPocket",MessageBoxButtons.OK,MessageBoxIcon.Error);return 1;}
    }
    static void Check(bool t,string what){if(!t)throw new Exception("FAIL: "+what);}
    static int SelfTest(){
        string temp=Path.Combine(Path.GetTempPath(),"RealtyPocket-test-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(temp);string path=Path.Combine(temp,"catalog.json");
        try{
            string html="<html><head><title>Страница</title><meta property='og:title' content='Квартира &amp; ЖК'><meta content='/pic.png' property='og:image'><script type='application/ld+json'>{\"@type\":\"Apartment\",\"name\":\"Квартира тест\",\"address\":{\"addressLocality\":\"Москва\",\"streetAddress\":\"Тестовая 1\"},\"offers\":{\"price\":12345678},\"floorSize\":{\"value\":52},\"numberOfRooms\":2}</script></head></html>";
            var r=Importer.Parse(html,"https://example.com/flat");Check(r.Entry.Title=="Квартира тест","title");Check(r.Entry.Price=="12345678"&&r.Entry.Area=="52"&&r.Entry.Rooms=="2","structured facts");Check(r.Entry.Address=="Москва, Тестовая 1","address");Check(r.ImageUrl=="https://example.com/pic.png","image");
            var payload=new Dictionary<string,object>{{"url","https://example.com/flat"},{"metadata",html},{"price","12 345 678 ₽"},{"complex","Тестовый ЖК"}};
            var captured=Importer.FromBrowser("RealtyPocket/2\n"+Data.Json().Serialize(payload));Check(captured.Entry.Price=="12 345 678 ₽"&&captured.Entry.Complex=="Тестовый ЖК"&&captured.Entry.Area=="52","browser capture");
            var fallback=Importer.Parse("<title>Объявление &amp; тест</title>","https://example.com");Check(fallback.Entry.Title=="Объявление & тест"&&String.IsNullOrEmpty(fallback.Entry.Price),"no invented price");
            Check(Data.Key("javascript:alert(1)")=="","reject unsafe link");Check(Data.Key("https://example.com/flat/#details")==Data.Key("https://example.com/flat"),"canonical duplicate");
            var e=r.Entry;e.Id="one";e.Status="Избранное";e.Notes="метро рядом";e.Updated=DateTime.UtcNow.ToString("o");Data.Save(path,new List<Entry>{e});var entries=Data.Load(path);Check(entries.Count==1&&entries[0].Title==e.Title,"persist reload");Check(Data.Matches(entries[0],"метро Москва","Избранное")&&!Data.Matches(entries[0],"метро","Архив"),"search and status filter");
            Check(new Filters{MinPrice="12 млн",MaxPrice="13 млн",MinArea="50",MaxArea="55",Rooms="2",Address="Москва"}.Match(entries[0]),"range and categorical filters");Check(!new Filters{MinPrice="13 млн"}.Match(entries[0]),"outside price");Check(!new Filters{MinArea="60",MaxArea="50"}.Valid(),"invalid interval");
            entries[0].Notes="=HYPERLINK(\"https://example.com\")";string xl=Path.Combine(temp,"test.xlsx");ExcelExport.Write(xl,entries);using(var zip=ZipFile.OpenRead(xl)){Check(zip.GetEntry("[Content_Types].xml")!=null&&zip.GetEntry("xl/styles.xml")!=null,"xlsx package");using(var sr=new StreamReader(zip.GetEntry("xl/worksheets/sheet1.xml").Open())){var xml=sr.ReadToEnd();var doc=new XmlDocument();doc.LoadXml(xml);Check(xml.Contains("inlineStr")&&xml.Contains("HYPERLINK")&&!xml.Contains("<f>")&&xml.Contains("12345678")&&xml.Contains("A1:N2"),"xlsx cells and formula safety");}}entries[0].Notes="новые заметки";Data.Save(path,entries);Check(Data.Load(path)[0].Notes=="новые заметки"&&File.Exists(path+".bak"),"edit and backup");
            using(var img=new Bitmap(12,12))using(var m=new MemoryStream()){img.Save(m,System.Drawing.Imaging.ImageFormat.Png);var first=Importer.Thumbnail(m.ToArray());Check(first.Length>20,"photo");var legacy=new Entry{Photo=first};Check(Gallery.Images(legacy).Count==1&&Gallery.Images(legacy)[0].Data==first,"legacy photo migration");var updated=new Entry{Photo=first,Photos=new List<GalleryImage>{new GalleryImage{Kind="Фото",Data=first},new GalleryImage{Kind="Планировка",Data=first}}};Check(Gallery.Images(updated).Count==2&&Gallery.Images(updated)[1].Kind=="Планировка","gallery metadata");}
            using(var window=new MainForm(path)){window.StartPosition=FormStartPosition.Manual;window.Location=new Point(-16000,-16000);window.Show();Application.DoEvents();Check(window.Controls.Count>0,"form construction");window.Exercise();window.Hide();}
            var previewEntries=Data.Load(path);var example=previewEntries.First(x=>x.Title=="ЖК Северный парк");example.Photo="";example.Photos=new List<GalleryImage>();example.Address="Москва, район Северный";var demo=new[]{new[]{"ЖК Речной квартал","9 800 000 ₽","37,8","1","Рассматриваю","Москва, набережная"},new[]{"ЖК Садовый","7 250 000 ₽","28,6","Студия","Новый","Москва, Садовый район"},new[]{"ЖК Белые башни","18 900 000 ₽","76,2","3","Рассматриваю","Москва, северо-запад"},new[]{"ЖК Лесная аллея","10 350 000 ₽","48,1","2","Избранное","Новая Москва"},new[]{"ЖК Парк Авеню","15 600 000 ₽","60,3","2","Архив","Москва, юго-запад"}};
            previewEntries=new List<Entry>{example};for(int i=0;i<demo.Length;i++){var d=demo[i];previewEntries.Add(new Entry{Id="demo-"+i,Title=d[0],Price=d[1],Area=d[2],Rooms=d[3],Status=d[4],Address=d[5],Updated=DateTime.UtcNow.AddDays(-i-1).ToString("o")});}Data.Save(path,previewEntries);
            using(var window=new MainForm(path)){window.StartPosition=FormStartPosition.Manual;window.Location=new Point(-16000,-16000);window.Show();Application.DoEvents();foreach(bool dark in new[]{false,true}){window.PreviewTheme(dark);window.PerformLayout();Application.DoEvents();using(var bmp=new Bitmap(window.Width,window.Height)){window.DrawToBitmap(bmp,new Rectangle(0,0,bmp.Width,bmp.Height));bmp.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,dark?"PREVIEW-DARK.png":"PREVIEW-LIGHT.png"),System.Drawing.Imaging.ImageFormat.Png);}}window.PreviewEditor();window.PerformLayout();Application.DoEvents();using(var bmp=new Bitmap(window.Width,window.Height)){window.DrawToBitmap(bmp,new Rectangle(0,0,bmp.Width,bmp.Height));bmp.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"PREVIEW-EDITOR.png"),System.Drawing.Imaging.ImageFormat.Png);}window.Hide();}
            Data.Save(path,new List<Entry>());Check(Data.Load(path).Count==0,"delete persist");File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"TEST-RESULT.txt"),"PASS: parsing, browser capture, numeric and categorical filters, legacy photo migration and gallery, XLSX package and formula-safe export, Workspace table and inspector, light/dark theme persistence, app icon, card view, missing fields, link validation, deduplication key, persistence, search, backup, image, form construction, UI save/search/filter/edit, deletion.",Encoding.UTF8);return 0;
        }catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"TEST-RESULT.txt"),ex.ToString(),Encoding.UTF8);return 1;}
        finally{foreach(var f in Directory.GetFiles(temp))File.Delete(f);Directory.Delete(temp);}
    }
}
}


