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
public class MainForm : Form {
    readonly string path; List<Entry> items; Entry current; bool loading, busy;
    readonly TextBox search=new TextBox(),link=new TextBox(),title=new TextBox(),complex=new TextBox(),address=new TextBox(),price=new TextBox(),area=new TextBox(),rooms=new TextBox(),notes=new TextBox(),desc=new TextBox();
    readonly ComboBox filter=new ComboBox(),status=new ComboBox(),roomFilter=new ComboBox();
    readonly TextBox minPrice=new TextBox(),maxPrice=new TextBox(),minArea=new TextBox(),maxArea=new TextBox(),complexFilter=new TextBox(),addressFilter=new TextBox();
    readonly DataGridView grid=new DataGridView();readonly PictureBox picture=new PictureBox();readonly FlowLayoutPanel cards=new FlowLayoutPanel();bool cardsMode=true;string cardSelectedId="";
    readonly Label count=new Label(),message=new Label();readonly Button fetch=new Button(),save=new Button(),create=new Button(),remove=new Button();
    string photo;List<GalleryImage> gallery=new List<GalleryImage>();int galleryIndex=0;readonly Label galleryCount=new Label();readonly Color ink=Color.FromArgb(25,40,52), accent=Color.FromArgb(0,123,117), bg=Color.FromArgb(245,248,250);
    public MainForm(string db) {
        path=db;items=Data.Load(path);Text="RealtyPocket 2.0 — мой каталог недвижимости";Size=new Size(1280,840);MinimumSize=new Size(960,650);StartPosition=FormStartPosition.CenterScreen;Font=new Font("Segoe UI",10);BackColor=bg;ForeColor=ink;
        var top=new Panel{Dock=DockStyle.Top,Height=82,BackColor=Color.White,Padding=new Padding(20,12,16,8)};var topLine=new Panel{Dock=DockStyle.Bottom,Height=3,BackColor=accent};top.Controls.Add(topLine);
        var logo=new Label{Text="RealtyPocket 2.0",Font=new Font("Segoe UI Semibold",21,FontStyle.Bold),ForeColor=ink,AutoSize=true,Location=new Point(20,10)};
        var sub=new Label{Text="Личный каталог  •  Локальное хранение  •  Недвижимость",ForeColor=Color.FromArgb(95,112,127),AutoSize=true,Location=new Point(22,46)};top.Controls.Add(logo);top.Controls.Add(sub);
        var work=new SplitContainer{Dock=DockStyle.Fill,SplitterWidth=7,FixedPanel=FixedPanel.None,BackColor=Color.Silver};
        work.Size=new Size(1100,680);work.SplitterDistance=510;work.Panel1MinSize=360;work.Panel2MinSize=380;
        var left=new Panel{Dock=DockStyle.Fill,BackColor=bg,Padding=new Padding(16,12,12,12)};
        var controls=new TableLayoutPanel{Dock=DockStyle.Top,Height=112,ColumnCount=2,RowCount=3}; controls.RowStyles.Add(new RowStyle(SizeType.Absolute,34));controls.RowStyles.Add(new RowStyle(SizeType.Absolute,36));controls.RowStyles.Add(new RowStyle(SizeType.Absolute,40));controls.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,60));controls.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,40));
        var heading=new Label{Text="Каталог объектов",AutoSize=true,Font=new Font("Segoe UI Semibold",15,FontStyle.Bold),Dock=DockStyle.Fill};controls.Controls.Add(heading,0,0);controls.Controls.Add(count,1,0);count.Dock=DockStyle.Fill;count.TextAlign=ContentAlignment.MiddleRight;
        search.Dock=DockStyle.Fill;search.AccessibleName="Поиск объектов";var help=new ToolTip();help.SetToolTip(search,"Поиск по названию, ЖК, адресу, цене, ссылке и заметкам");controls.Controls.Add(search,0,1);filter.Dock=DockStyle.Fill;filter.DropDownStyle=ComboBoxStyle.DropDownList;filter.Items.AddRange(new object[]{"Все","Новый","Рассматриваю","Избранное","Архив"});filter.SelectedIndex=0;controls.Controls.Add(filter,1,1);
        MakeButton(create,"+ Новый объект",true);controls.Controls.Add(create,0,2);var export=new Button();MakeButton(export,"Резервная копия",false);controls.Controls.Add(export,1,2);
        grid.Dock=DockStyle.Fill;grid.BackgroundColor=Color.White;grid.BorderStyle=BorderStyle.None;grid.ReadOnly=true;grid.AllowUserToAddRows=false;grid.AllowUserToDeleteRows=false;grid.RowHeadersVisible=false;grid.SelectionMode=DataGridViewSelectionMode.FullRowSelect;grid.MultiSelect=true;grid.AutoSizeRowsMode=DataGridViewAutoSizeRowsMode.AllCells;grid.AutoSizeColumnsMode=DataGridViewAutoSizeColumnsMode.Fill;grid.DefaultCellStyle.WrapMode=DataGridViewTriState.True;grid.DefaultCellStyle.SelectionBackColor=Color.FromArgb(213,239,235);grid.DefaultCellStyle.SelectionForeColor=ink;grid.ColumnHeadersDefaultCellStyle.BackColor=Color.FromArgb(229,234,240);grid.EnableHeadersVisualStyles=false;
        grid.Columns.Add("title","Объект / ЖК");grid.Columns.Add("price","Цена");grid.Columns.Add("area","м²");grid.Columns.Add("status","Статус");grid.Columns[0].FillWeight=48;grid.Columns[1].FillWeight=23;grid.Columns[2].FillWeight=12;grid.Columns[3].FillWeight=17;grid.CellBorderStyle=DataGridViewCellBorderStyle.SingleHorizontal;grid.GridColor=Color.FromArgb(230,235,239);grid.ColumnHeadersHeight=37;grid.RowTemplate.Height=48;grid.AlternatingRowsDefaultCellStyle.BackColor=Color.FromArgb(248,250,251);
        var extra=new TableLayoutPanel{Dock=DockStyle.Top,Height=205,ColumnCount=4,RowCount=5,Padding=new Padding(0,6,0,6)};extra.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,83));extra.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,50));extra.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,30));extra.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,50));for(int i=0;i<5;i++)extra.RowStyles.Add(new RowStyle(SizeType.Absolute,38));
        FilterRow(extra,0,"Цена от",minPrice,"до",maxPrice);FilterRow(extra,1,"Площадь от",minArea,"до",maxArea);
        roomFilter.DropDownStyle=ComboBoxStyle.DropDownList;roomFilter.Items.AddRange(new object[]{"Все","Студия","1","2","3","4","5+"});roomFilter.SelectedIndex=0;
        FilterWide(extra,2,"Комнаты",roomFilter);FilterWide(extra,3,"ЖК",complexFilter);FilterWide(extra,4,"Адрес",addressFilter);
        var reset=new Button();MakeButton(reset,"Сброс",false);var exportExcel=new Button();MakeButton(exportExcel,"Excel (.xlsx)",true);var showFilters=new Button();MakeButton(showFilters,"Фильтры",false);extra.Visible=false;showFilters.Click+=delegate{extra.Visible=!extra.Visible;showFilters.Text=extra.Visible?"Скрыть":"Фильтры";};
        var toggleView=new Button();MakeButton(toggleView,"Таблица",false);var resetPanel=new TableLayoutPanel{Dock=DockStyle.Top,Height=44,ColumnCount=4};for(int c=0;c<4;c++)resetPanel.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,25));resetPanel.Controls.Add(showFilters,0,0);resetPanel.Controls.Add(reset,1,0);resetPanel.Controls.Add(toggleView,2,0);resetPanel.Controls.Add(exportExcel,3,0);
        help.SetToolTip(exportExcel,"В таблице выделите объекты Ctrl/Shift. Без выделения выгружаются все видимые объекты.");
        toggleView.Click+=delegate{cardsMode=!cardsMode;toggleView.Text=cardsMode?"Таблица":"Карточки";cards.Visible=cardsMode;grid.Visible=!cardsMode;if(cardsMode)ReloadCards();else ClearCards();};
        exportExcel.Click+=delegate{ExportXlsx();};reset.Click+=delegate{search.Clear();minPrice.Clear();maxPrice.Clear();minArea.Clear();maxArea.Clear();complexFilter.Clear();addressFilter.Clear();roomFilter.SelectedIndex=0;filter.SelectedIndex=0;};
        foreach(var box in new[]{minPrice,maxPrice,minArea,maxArea,complexFilter,addressFilter})box.TextChanged+=delegate{RefreshList();};roomFilter.SelectedIndexChanged+=delegate{RefreshList();};
        cards.Dock=DockStyle.Fill;cards.AutoScroll=true;cards.FlowDirection=FlowDirection.TopDown;cards.WrapContents=false;cards.Margin=new Padding(0);cards.BackColor=bg;cards.Padding=new Padding(0,8,2,0);cards.Resize+=delegate{foreach(Control card in cards.Controls)card.Width=Math.Max(260,cards.ClientSize.Width-28);};grid.Visible=false;
        left.Controls.Add(cards);left.Controls.Add(grid);left.Controls.Add(resetPanel);left.Controls.Add(extra);left.Controls.Add(controls);work.Panel1.Controls.Add(left);
        var right=new Panel{Dock=DockStyle.Fill,BackColor=Color.White,Padding=new Padding(14)};var form=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,ColumnCount=2,Padding=new Padding(2)};form.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,32));form.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,68));
        var scroller=new Panel{Dock=DockStyle.Fill,AutoScroll=true,BackColor=Color.White};scroller.Controls.Add(form);
        AddText(form,"Карточка объекта",new Font("Segoe UI Semibold",16,FontStyle.Bold));
        var urlRow=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=3,RowCount=1,Height=36,MinimumSize=new Size(0,36),MaximumSize=new Size(0,36),AutoSize=false};urlRow.RowStyles.Add(new RowStyle(SizeType.Absolute,36));urlRow.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));urlRow.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,88));urlRow.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,110));link.Dock=DockStyle.Fill;MakeButton(fetch,"Импорт",true);var browser=new Button();MakeButton(browser,"Из браузера",false);urlRow.Controls.Add(link,0,0);urlRow.Controls.Add(fetch,1,0);urlRow.Controls.Add(browser,2,0);AddRow(form,"Ссылка",urlRow);browser.Click+=delegate{CaptureImport();};
        AddRow(form,"Название *",title);AddRow(form,"ЖК",complex);AddRow(form,"Адрес",address);AddRow(form,"Цена",price);AddRow(form,"Площадь, м²",area);AddRow(form,"Комнаты",rooms);
        status.DropDownStyle=ComboBoxStyle.DropDownList;status.Items.AddRange(new object[]{"Новый","Рассматриваю","Избранное","Архив"});AddRow(form,"Статус",status);
        notes.Multiline=true;notes.ScrollBars=ScrollBars.Vertical;notes.Height=70;AddRow(form,"Мои заметки",notes);desc.Multiline=true;desc.ScrollBars=ScrollBars.Vertical;desc.Height=64;AddRow(form,"Описание",desc);
        var photoBox=new TableLayoutPanel{Dock=DockStyle.Fill,AutoSize=true,RowCount=4,ColumnCount=2};photoBox.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,50));photoBox.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,50));picture.Height=170;picture.Dock=DockStyle.Fill;picture.SizeMode=PictureBoxSizeMode.Zoom;picture.BackColor=bg;picture.Cursor=Cursors.Hand;photoBox.Controls.Add(picture,0,0);photoBox.SetColumnSpan(picture,2);galleryCount.TextAlign=ContentAlignment.MiddleCenter;galleryCount.Dock=DockStyle.Fill;galleryCount.Height=28;photoBox.Controls.Add(galleryCount,0,1);photoBox.SetColumnSpan(galleryCount,2);
        var prev=new Button();MakeButton(prev,"◀ Назад",false);var nextPhoto=new Button();MakeButton(nextPhoto,"Далее ▶",false);photoBox.Controls.Add(prev,0,2);photoBox.Controls.Add(nextPhoto,1,2);
        var pick=new Button();MakeButton(pick,"+ Фото",false);var plan=new Button();MakeButton(plan,"+ Планировки",false);photoBox.Controls.Add(pick,0,3);photoBox.Controls.Add(plan,1,3);
        var clear=new Button();MakeButton(clear,"Удалить выбранное",false);photoBox.RowCount=5;photoBox.Controls.Add(clear,0,4);photoBox.SetColumnSpan(clear,2);AddRow(form,"Галерея",photoBox);
        prev.Click+=delegate{MoveGallery(-1);};nextPhoto.Click+=delegate{MoveGallery(1);};plan.Click+=delegate{PickPhoto("Планировка");};picture.Click+=delegate{PreviewGallery();};
        var actions=new TableLayoutPanel{Dock=DockStyle.Bottom,Height=47,ColumnCount=3};for(int i=0;i<3;i++)actions.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,33.33f));MakeButton(save,"Сохранить",true);var open=new Button();MakeButton(open,"Открыть ссылку",false);MakeButton(remove,"Удалить",false);actions.Controls.Add(save,0,0);actions.Controls.Add(open,1,0);actions.Controls.Add(remove,2,0);
        message.Dock=DockStyle.Bottom;message.Height=50;message.Foreground();message.Text="Добавьте ссылку или заполните карточку вручную.";right.Controls.Add(scroller);right.Controls.Add(message);right.Controls.Add(actions);work.Panel2.Controls.Add(right);Controls.Add(work);Controls.Add(top);
        Shown+=delegate{work.SplitterDistance=Math.Max(360,Math.Min(work.Width-380,(int)(work.Width*.47)));};
        search.TextChanged+=delegate{RefreshList();};filter.SelectedIndexChanged+=delegate{RefreshList();};
        grid.CellClick+=delegate(object sender,DataGridViewCellEventArgs ev){if(!loading&&!busy&&ev.RowIndex>=0&&grid.Rows[ev.RowIndex].Tag is Entry)TrySelect((Entry)grid.Rows[ev.RowIndex].Tag);};grid.KeyUp+=delegate(object sender,KeyEventArgs ev){if(!loading&&!busy&&grid.CurrentRow!=null&&grid.CurrentRow.Tag is Entry&&(ev.KeyCode==Keys.Up||ev.KeyCode==Keys.Down||ev.KeyCode==Keys.Enter))TrySelect((Entry)grid.CurrentRow.Tag);};
        create.Click+=delegate{NewEntry();};save.Click+=delegate{SaveEntry();};remove.Click+=delegate{DeleteEntry();};open.Click+=delegate{if(Data.Key(link.Text)!="")try{Process.Start(link.Text.Trim());}catch(Exception ex){Tell(ex.Message);}else Tell("Введите действительную ссылку.");};
        fetch.Click+=async delegate{await Import();};export.Click+=delegate{Export();};pick.Click+=delegate{PickPhoto("Фото");};clear.Click+=delegate{RemovePhoto();};
        FormClosing+=delegate(object sender,FormClosingEventArgs ev){if(busy){ev.Cancel=true;Tell("Дождитесь окончания импорта.");}else if(!ConfirmDiscard())ev.Cancel=true;};
        RefreshList();NewEntry();
    }
    void MakeButton(Button b,string text,bool primary){b.Text=text;b.Dock=DockStyle.Fill;b.AutoSize=true;b.MinimumSize=new Size(0,31);b.FlatStyle=FlatStyle.Flat;b.FlatAppearance.BorderColor=primary?accent:Color.FromArgb(200,211,219);b.BackColor=primary?accent:Color.White;b.ForeColor=primary?Color.White:ink;b.Margin=new Padding(3);}
    void AddText(TableLayoutPanel p,string s,Font font){int i=p.RowCount;p.RowCount++;var l=new Label{Text=s,Font=font,AutoSize=true,Margin=new Padding(0,10,0,10),Dock=DockStyle.Fill};p.Controls.Add(l,0,i);p.SetColumnSpan(l,2);}
    void AddRow(TableLayoutPanel p,string s,Control c){int i=p.RowCount;p.RowCount++;p.RowStyles.Add(new RowStyle(SizeType.AutoSize));var l=new Label{Text=s,AutoSize=true,Anchor=AnchorStyles.Left,Margin=new Padding(0,7,3,7)};c.Dock=DockStyle.Fill;c.Margin=new Padding(3,4,0,4);p.Controls.Add(l,0,i);p.Controls.Add(c,1,i);}
    void FilterRow(TableLayoutPanel p,int row,string label,Control a,string to,Control b){p.Controls.Add(new Label{Text=label,Anchor=AnchorStyles.Left,AutoSize=true},0,row);p.Controls.Add(a,1,row);p.Controls.Add(new Label{Text=to,Anchor=AnchorStyles.Left,AutoSize=true},2,row);p.Controls.Add(b,3,row);a.Dock=b.Dock=DockStyle.Fill;}
    void FilterWide(TableLayoutPanel p,int row,string label,Control c){p.Controls.Add(new Label{Text=label,Anchor=AnchorStyles.Left,AutoSize=true},0,row);p.Controls.Add(c,1,row);p.SetColumnSpan(c,3);c.Dock=DockStyle.Fill;}
    Filters CurrentFilters(){return new Filters{MinPrice=minPrice.Text,MaxPrice=maxPrice.Text,MinArea=minArea.Text,MaxArea=maxArea.Text,Rooms=Convert.ToString(roomFilter.SelectedItem),Complex=complexFilter.Text,Address=addressFilter.Text};}
    List<Entry> VisibleEntries(){var f=CurrentFilters();return !f.Valid()?new List<Entry>():items.Where(x=>Data.Matches(x,search.Text,Convert.ToString(filter.SelectedItem))&&f.Match(x)).OrderByDescending(x=>x.Updated).ToList();}
    void Tell(string s){message.Text=s;}
    void RefreshList(){loading=true;grid.Rows.Clear();foreach(var e in VisibleEntries()){int i=grid.Rows.Add(e.Title+(String.IsNullOrEmpty(e.Complex)?"":"\n"+e.Complex),e.Price,e.Area,e.Status);grid.Rows[i].Tag=e;if(current!=null&&current.Id==e.Id)grid.Rows[i].Selected=true;}grid.ClearSelection();cardSelectedId="";count.Text=CurrentFilters().Valid()?grid.Rows.Count+" из "+items.Count:"Проверьте диапазоны";loading=false;ReloadCards();}
    void ClearCards(){while(cards.Controls.Count>0){var c=cards.Controls[0];foreach(var p in c.Controls.OfType<PictureBox>())if(p.Image!=null){p.Image.Dispose();p.Image=null;}cards.Controls.Remove(c);c.Dispose();}}
    void ReloadCards(){if(!cardsMode)return;cards.SuspendLayout();try{ClearCards();var shown=VisibleEntries();if(shown.Count==0){cards.Controls.Add(new Panel{Width=Math.Max(260,cards.ClientSize.Width-28),Height=82,BackColor=Color.White,Controls={new Label{Text=items.Count==0?"Объектов пока нет. Добавьте ссылку или карточку вручную.":"Нет объектов по текущим фильтрам. Попробуйте сбросить их.",Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleCenter,ForeColor=Color.FromArgb(95,112,127)}}});return;}
        foreach(var e in shown.Take(100)){
            var panel=new Panel{Width=Math.Max(260,cards.ClientSize.Width-28),Height=111,BackColor=Color.White,BorderStyle=BorderStyle.FixedSingle,Margin=new Padding(0,0,0,8),Tag=e,Cursor=Cursors.Hand};
            var pic=new PictureBox{Location=new Point(9,9),Size=new Size(104,91),SizeMode=PictureBoxSizeMode.Zoom,BackColor=Color.FromArgb(236,243,244),Cursor=Cursors.Hand};
            var photos=Gallery.Images(e);if(photos.Count>0)try{using(var memory=new MemoryStream(Convert.FromBase64String(photos[0].Data)))using(var image=System.Drawing.Image.FromStream(memory))pic.Image=new Bitmap(image);}catch(Exception){}
            var name=new Label{Text=e.Title,Location=new Point(124,9),Size=new Size(panel.Width-132,41),Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Top,Font=new Font("Segoe UI Semibold",11,FontStyle.Bold),AutoEllipsis=true,Cursor=Cursors.Hand};
            var details=new Label{Text=String.Join(" · ",new[]{e.Complex,e.Area==null||e.Area==""?"":e.Area+" м²",e.Rooms==null||e.Rooms==""?"":e.Rooms+" комн."}.Where(x=>!String.IsNullOrWhiteSpace(x))),Location=new Point(124,50),Size=new Size(panel.Width-132,24),Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Top,ForeColor=Color.FromArgb(95,112,127),AutoEllipsis=true,Cursor=Cursors.Hand};
            var cost=new Label{Text=(e.Price??"")+"   "+(e.Status??""),Location=new Point(124,77),Size=new Size(panel.Width-132,23),Anchor=AnchorStyles.Left|AnchorStyles.Right|AnchorStyles.Top,Font=new Font("Segoe UI Semibold",10,FontStyle.Bold),ForeColor=accent,AutoEllipsis=true,Cursor=Cursors.Hand};
            EventHandler choose=delegate{if(busy)return;TrySelect(e);if(current!=null&&current.Id==e.Id){cardSelectedId=e.Id;grid.ClearSelection();foreach(DataGridViewRow row in grid.Rows)if(((Entry)row.Tag).Id==e.Id)row.Selected=true;HighlightCards();}};
            foreach(Control c in new Control[]{panel,pic,name,details,cost})c.Click+=choose;panel.Controls.Add(pic);panel.Controls.Add(name);panel.Controls.Add(details);panel.Controls.Add(cost);cards.Controls.Add(panel);
        }
        if(shown.Count>100)cards.Controls.Add(new Panel{Width=Math.Max(260,cards.ClientSize.Width-28),Height=55,Controls={new Label{Text="Первые 100 объектов. Для полного списка переключитесь на таблицу.",Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleCenter}}});HighlightCards();
        }finally{cards.ResumeLayout();}}
    void HighlightCards(){foreach(Control c in cards.Controls){var e=c.Tag as Entry;if(e!=null)c.BackColor=e.Id==cardSelectedId?Color.FromArgb(218,242,238):Color.White;}}
    void RenderGallery(){photo=gallery.Count>0?gallery[0].Data:"";if(picture.Image!=null){picture.Image.Dispose();picture.Image=null;}if(gallery.Count==0){galleryIndex=0;galleryCount.Text="Нет изображений";return;}galleryIndex=Math.Max(0,Math.Min(gallery.Count-1,galleryIndex));var selected=gallery[galleryIndex];galleryCount.Text=(galleryIndex+1)+" / "+gallery.Count+" · "+selected.Kind;
        try{using(var m=new MemoryStream(Convert.FromBase64String(selected.Data)))using(var image=System.Drawing.Image.FromStream(m)){picture.Image=new Bitmap(image);}}catch(Exception){galleryCount.Text+=" · не удалось открыть";}}
    void AddPhoto(string data,string kind){if(String.IsNullOrEmpty(data)||gallery.Any(x=>x.Data==data))return;if(gallery.Count>=12){Tell("Максимум 12 изображений на объект.");return;}gallery.Add(new GalleryImage{Data=data,Kind=kind});galleryIndex=gallery.Count-1;RenderGallery();}
    void MoveGallery(int amount){if(gallery.Count==0)return;galleryIndex=(galleryIndex+amount+gallery.Count)%gallery.Count;RenderGallery();}
    void RemovePhoto(){if(busy||gallery.Count==0)return;gallery.RemoveAt(galleryIndex);RenderGallery();Tell("Изображение убрано. Сохраните карточку.");}
    void PreviewGallery(){if(picture.Image==null)return;using(var viewer=new Form{Text=galleryCount.Text,Size=new Size(1000,760),StartPosition=FormStartPosition.CenterParent})using(var copy=new Bitmap(picture.Image)){var large=new PictureBox{Dock=DockStyle.Fill,SizeMode=PictureBoxSizeMode.Zoom,Image=copy,BackColor=Color.FromArgb(230,235,240)};viewer.Controls.Add(large);viewer.ShowDialog(this);}}
    void SelectEntry(Entry e){current=e;title.Text=e.Title;link.Text=e.Link;complex.Text=e.Complex;address.Text=e.Address;price.Text=e.Price;area.Text=e.Area;rooms.Text=e.Rooms;notes.Text=e.Notes;desc.Text=e.Description;status.SelectedItem=e.Status;if(status.SelectedIndex<0)status.SelectedIndex=0;gallery=Gallery.Images(e);galleryIndex=0;RenderGallery();Tell("Карточка открыта. Сохраните изменения перед переходом.");}
    bool Dirty(){return current!=null && (title.Text!=(current.Title??"")||link.Text!=(current.Link??"")||complex.Text!=(current.Complex??"")||address.Text!=(current.Address??"")||price.Text!=(current.Price??"")||area.Text!=(current.Area??"")||rooms.Text!=(current.Rooms??"")||notes.Text!=(current.Notes??"")||desc.Text!=(current.Description??"")||!Gallery.Equal(gallery,Gallery.Images(current))||Convert.ToString(status.SelectedItem)!=(current.Status??"Новый"));}
    bool ConfirmDiscard(){return !Dirty() || MessageBox.Show("Есть несохранённые изменения. Продолжить без сохранения?","RealtyPocket",MessageBoxButtons.YesNo,MessageBoxIcon.Question)==DialogResult.Yes;}
    void TrySelect(Entry e){if(current!=null&&current.Id==e.Id)return;if(ConfirmDiscard())SelectEntry(e);else grid.ClearSelection();}
    void NewEntry(){if(busy||!ConfirmDiscard())return;SelectEntry(new Entry{Id=Guid.NewGuid().ToString("N"),Status="Новый"});grid.ClearSelection();cardSelectedId="";HighlightCards();Tell("Вставьте ссылку для импорта или заполните вручную.");}
    void SaveEntry(){if(busy)return;if(String.IsNullOrWhiteSpace(title.Text)){Tell("Укажите название объекта.");return;}if(link.Text.Trim()!=""&&Data.Key(link.Text.Trim())==""){Tell("Укажите действительную HTTP/HTTPS-ссылку или оставьте поле пустым.");return;}
        var key=Data.Key(link.Text.Trim());if(key!=""&&items.Any(e=>e.Id!=current.Id&&Data.Key(e.Link)==key)){Tell("Такая ссылка уже сохранена. Найдите объект в каталоге.");return;}
        var e2=new Entry{Id=current.Id,Title=title.Text.Trim(),Link=link.Text.Trim(),Complex=complex.Text.Trim(),Address=address.Text.Trim(),Price=price.Text.Trim(),Area=area.Text.Trim(),Rooms=rooms.Text.Trim(),Notes=notes.Text,Description=desc.Text,Photo=photo,Photos=gallery.Select(x=>new GalleryImage{Kind=x.Kind,Data=x.Data}).ToList(),Status=Convert.ToString(status.SelectedItem),Updated=DateTime.UtcNow.ToString("o")};
        var next=items.Where(e=>e.Id!=e2.Id).ToList();next.Add(e2);try{Data.Save(path,next);items=next;current=e2;RefreshList();Tell("Объект сохранён.");}catch(Exception ex){Tell("Не удалось сохранить: "+ex.Message);}
    }
    void DeleteEntry(){if(busy||!items.Any(e=>e.Id==current.Id)){Tell("Сначала выберите сохранённый объект.");return;}if(MessageBox.Show("Удалить этот объект из каталога?","Удаление",MessageBoxButtons.YesNo,MessageBoxIcon.Question)!=DialogResult.Yes)return;
        var next=items.Where(e=>e.Id!=current.Id).ToList();try{Data.Save(path,next);items=next;current=null;RefreshList();NewEntry();Tell("Объект удалён.");}catch(Exception ex){Tell(ex.Message);}
    }
    async Task Import(){if(busy)return;string url=link.Text.Trim(),key=Data.Key(url);if(key==""){Tell("Введите действительную HTTP/HTTPS-ссылку.");return;}var existing=items.FirstOrDefault(x=>Data.Key(x.Link)==key);if(existing!=null&&existing.Id!=current.Id){if(ConfirmDiscard()){SelectEntry(existing);Tell("Этот объект уже в каталоге.");}return;}
        busy=true;fetch.Enabled=save.Enabled=create.Enabled=remove.Enabled=grid.Enabled=false;Tell("Загружаю страницу…");try{var r=await Task.Run(()=>Importer.Fetch(url));var e=r.Entry;
            ApplyImport(e);
            Tell("Проверьте извлечённые данные и заполните пропуски. Нажмите «Сохранить».");}
        catch(Exception ex){Tell("Не удалось получить данные. Ссылка сохранится при ручном заполнении. "+ex.Message);}
        finally{busy=false;fetch.Enabled=save.Enabled=create.Enabled=remove.Enabled=grid.Enabled=true;}
    }
    void ApplyImport(Entry e){if(!String.IsNullOrWhiteSpace(e.Title))title.Text=e.Title;if(!String.IsNullOrWhiteSpace(e.Complex))complex.Text=e.Complex;if(!String.IsNullOrWhiteSpace(e.Address))address.Text=e.Address;if(!String.IsNullOrWhiteSpace(e.Price))price.Text=e.Price;if(!String.IsNullOrWhiteSpace(e.Area))area.Text=e.Area;if(!String.IsNullOrWhiteSpace(e.Rooms))rooms.Text=e.Rooms;if(!String.IsNullOrWhiteSpace(e.Description))desc.Text=e.Description;if(!String.IsNullOrWhiteSpace(e.Photo))AddPhoto(e.Photo,"Фото");}
    void CaptureImport(){if(busy)return;try{var r=Importer.FromBrowser(Clipboard.GetText());var e=r.Entry;var key=Data.Key(e.Link);var existing=items.FirstOrDefault(x=>Data.Key(x.Link)==key);
        if(existing!=null && existing.Id!=current.Id){if(ConfirmDiscard()){SelectEntry(existing);Tell("Такой объект уже сохранён.");}return;}
        if(current!=null&&Data.Key(current.Link)!=key&&(items.Any(x=>x.Id==current.Id)||Dirty())){if(!ConfirmDiscard())return;SelectEntry(new Entry{Id=Guid.NewGuid().ToString("N"),Status="Новый"});grid.ClearSelection();}
        link.Text=e.Link;ApplyImport(e);Tell("Данные открытой страницы получены. Проверьте поля и сохраните карточку.");
    }catch(Exception ex){Tell(ex.Message);}}
    void PickPhoto(string kind){if(busy)return;using(var d=new OpenFileDialog{Filter="Изображения|*.jpg;*.jpeg;*.png;*.bmp;*.gif",Multiselect=true})if(d.ShowDialog()==DialogResult.OK){int before=gallery.Count;int failed=0;foreach(var file in d.FileNames){if(gallery.Count>=12)break;try{if(new FileInfo(file).Length>12*1024*1024)throw new IOException("Максимум 12 МБ.");AddPhoto(Importer.Thumbnail(File.ReadAllBytes(file),kind=="Планировка"?1400:800,kind=="Планировка"?1100:600),kind);}catch(Exception){failed++;}}Tell("Добавлено: "+(gallery.Count-before)+". Не обработано: "+failed+". До 12 изображений на объект. Сохраните карточку.");}}
    public void Exercise(){title.Text="Тест интерфейса";link.Text="https://example.com/ui";complex.Text="Тестовый ЖК";notes.Text="Заметка проверки";price.Text="8 500 000";area.Text="39,5";rooms.Text="1";using(var img=new Bitmap(12,12))using(var m=new MemoryStream()){img.Save(m,System.Drawing.Imaging.ImageFormat.Png);AddPhoto(Importer.Thumbnail(m.ToArray()),"Фото");}using(var img=new Bitmap(15,15))using(var m=new MemoryStream()){img.Save(m,System.Drawing.Imaging.ImageFormat.Png);AddPhoto(Importer.Thumbnail(m.ToArray()),"Планировка");}SaveEntry();if(Data.Load(path).Single(x=>x.Title=="Тест интерфейса").Photos.Count!=2)throw new Exception("FAIL: persisted gallery");MoveGallery(-1);if(galleryIndex!=0)throw new Exception("FAIL: gallery navigation");if(!Data.Load(path).Any(x=>x.Title=="Тест интерфейса"))throw new Exception("FAIL: UI Save");search.Text="Заметка проверки";if(grid.Rows.Count!=1)throw new Exception("FAIL: UI search");filter.SelectedItem="Архив";if(grid.Rows.Count!=0)throw new Exception("FAIL: UI filter");filter.SelectedItem="Все";minPrice.Text="9 млн";if(grid.Rows.Count!=0)throw new Exception("FAIL: UI price filter");minPrice.Text="8 млн";maxArea.Text="40";complexFilter.Text="Тестовый";roomFilter.SelectedItem="1";if(grid.Rows.Count!=1||cards.Controls.Count!=1||!(cards.Controls[0].Tag is Entry))throw new Exception("FAIL: UI combined filters and card render");notes.Text="Изменено";SaveEntry();if(!Data.Load(path).Any(x=>x.Notes=="Изменено"))throw new Exception("FAIL: UI edit");search.Clear();minPrice.Clear();maxArea.Clear();complexFilter.Clear();roomFilter.SelectedIndex=0;if(cards.Controls.Count!=2)throw new Exception("FAIL: restored card list");}
    List<Entry> ExcelSelection(){if(cardsMode&&!String.IsNullOrEmpty(cardSelectedId))return VisibleEntries().Where(e=>e.Id==cardSelectedId).ToList();if(cardsMode)return VisibleEntries();var selected=grid.SelectedRows.Cast<DataGridViewRow>().Where(r=>r.Tag is Entry).Select(r=>(Entry)r.Tag).Distinct().ToList();return selected.Count>0?selected:VisibleEntries();}
    void ExportXlsx(){var list=ExcelSelection();if(list.Count==0){Tell("Нет объектов для экспорта.");return;}using(var d=new SaveFileDialog{Filter="Книга Excel|*.xlsx",FileName="realtypocket-"+DateTime.Now.ToString("yyyy-MM-dd")+".xlsx",Title="Экспорт "+list.Count+" объектов в Excel"})if(d.ShowDialog()==DialogResult.OK)try{ExcelExport.Write(d.FileName,list);Tell("Экспортировано объектов: "+list.Count+".");}catch(Exception ex){Tell("Ошибка экспорта: "+ex.Message);}}
    void Export(){using(var d=new SaveFileDialog{Filter="Резервная копия JSON|*.json",FileName="realtypocket-backup-"+DateTime.Now.ToString("yyyy-MM-dd")+".json"})if(d.ShowDialog()==DialogResult.OK)try{if(String.Equals(Path.GetFullPath(d.FileName),Path.GetFullPath(path),StringComparison.OrdinalIgnoreCase)){Tell("Выберите отдельный файл для копии.");return;}File.WriteAllText(d.FileName,Data.Json().Serialize(items),new UTF8Encoding(false));Tell("Резервная копия создана.");}catch(Exception ex){Tell(ex.Message);}}
}
static class LabelStyle {public static void Foreground(this Label l){l.ForeColor=Color.FromArgb(33,88,84);l.AutoEllipsis=false;l.Padding=new Padding(4);}}
static class Program {
    [STAThread] static int Main(string[] args) {
        Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
        if(args.Length>0&&args[0]=="--self-test")return SelfTest();
        if(args.Length==2&&args[0]=="--check-link"){try{var r=Importer.Fetch(args[1]);File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"IMPORT-RESULT.txt"),"Title: "+(!String.IsNullOrEmpty(r.Entry.Title))+"; description: "+(!String.IsNullOrEmpty(r.Entry.Description))+"; price: "+(!String.IsNullOrEmpty(r.Entry.Price))+"; photo: "+(!String.IsNullOrEmpty(r.Entry.Photo)),Encoding.UTF8);return 0;}catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"IMPORT-RESULT.txt"),ex.Message,Encoding.UTF8);return 1;}}
        string path=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"RealtyPocket","catalog.json");
        try{bool created;using(var mutex=new System.Threading.Mutex(true,"Local\\RealtyPocket-Catalog-v2",out created)){if(!created){MessageBox.Show("Каталог уже открыт.","RealtyPocket");return 0;}Application.Run(new MainForm(path));return 0;}}catch(Exception ex){MessageBox.Show("Не удалось открыть каталог. База не изменена.\n"+ex.Message,"RealtyPocket",MessageBoxButtons.OK,MessageBoxIcon.Error);return 1;}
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
            using(var window=new MainForm(path)){window.StartPosition=FormStartPosition.Manual;window.Location=new Point(-16000,-16000);window.Show();Application.DoEvents();Check(window.Controls.Count>0,"form construction");window.Exercise();window.PerformLayout();Application.DoEvents();using(var bmp=new Bitmap(window.Width,window.Height)){window.DrawToBitmap(bmp,new Rectangle(0,0,bmp.Width,bmp.Height));bmp.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"PREVIEW-TEST.png"),System.Drawing.Imaging.ImageFormat.Png);}window.Hide();}
            Data.Save(path,new List<Entry>());Check(Data.Load(path).Count==0,"delete persist");File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"TEST-RESULT.txt"),"PASS: parsing, browser capture, numeric and categorical filters, legacy photo migration and gallery, XLSX package and formula-safe export, card view, missing fields, link validation, deduplication key, persistence, search, backup, image, form construction, UI save/search/filter/edit, deletion.",Encoding.UTF8);return 0;
        }catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"TEST-RESULT.txt"),ex.ToString(),Encoding.UTF8);return 1;}
        finally{foreach(var f in Directory.GetFiles(temp))File.Delete(f);Directory.Delete(temp);}
    }
}
}

