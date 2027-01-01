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

namespace RealtyPocket {
public class Entry {
    public string Id {get;set;} public string Title {get;set;} public string Link {get;set;}
    public string Complex {get;set;} public string Address {get;set;} public string Price {get;set;}
    public string Area {get;set;} public string Rooms {get;set;} public string Status {get;set;}
    public string Notes {get;set;} public string Description {get;set;} public string Photo {get;set;}
    public string Updated {get;set;}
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
                var node=Objects(tree).FirstOrDefault(d=> SafeGet(d,"@type").Split('/').Last().In("RealEstateListing","Apartment","House","SingleFamilyResidence","Accommodation","Residence","Product"));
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
    static bool In(this string s,params string[] candidates){return candidates.Contains(s);}
    public static byte[] Download(string link,int max,out string contentType,out string finalUrl) {
        if(Data.Key(link)=="")throw new InvalidOperationException("Нужна ссылка HTTP или HTTPS.");
        var request=(HttpWebRequest)WebRequest.Create(link);request.UserAgent="RealtyPocket/1.0";request.Timeout=10000;request.ReadWriteTimeout=10000;request.AutomaticDecompression=DecompressionMethods.GZip|DecompressionMethods.Deflate;request.MaximumAutomaticRedirections=4;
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
    public static string Thumbnail(byte[] data){
        using(var mem=new MemoryStream(data))using(var img=ImageObject(mem)){
            if(img.Width>10000||img.Height>10000)throw new IOException("Слишком большое изображение.");
            float scale=Math.Min(1f,Math.Min(800f/img.Width,600f/img.Height));
            using(var small=new Bitmap(Math.Max(1,(int)(img.Width*scale)),Math.Max(1,(int)(img.Height*scale))))
            using(var g=Graphics.FromImage(small))using(var output=new MemoryStream()){
                g.Clear(Color.White);g.InterpolationMode=System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;g.DrawImage(img,0,0,small.Width,small.Height);small.Save(output,System.Drawing.Imaging.ImageFormat.Jpeg);return Convert.ToBase64String(output.ToArray());
            }
        }
    }
    static System.Drawing.Image ImageObject(Stream s){return System.Drawing.Image.FromStream(s,true,true);}
}
public class MainForm : Form {
    readonly string path; List<Entry> items; Entry current; bool loading, busy;
    readonly TextBox search=new TextBox(),link=new TextBox(),title=new TextBox(),complex=new TextBox(),address=new TextBox(),price=new TextBox(),area=new TextBox(),rooms=new TextBox(),notes=new TextBox(),desc=new TextBox();
    readonly ComboBox filter=new ComboBox(),status=new ComboBox();
    readonly DataGridView grid=new DataGridView();readonly PictureBox picture=new PictureBox();
    readonly Label count=new Label(),message=new Label();readonly Button fetch=new Button(),save=new Button(),create=new Button(),remove=new Button();
    string photo;readonly Color ink=Color.FromArgb(25,40,52), accent=Color.FromArgb(0,123,117), bg=Color.FromArgb(245,248,250);
    public MainForm(string db) {
        path=db;items=Data.Load(path);Text="RealtyPocket — мой каталог недвижимости";Size=new Size(1190,790);MinimumSize=new Size(900,620);StartPosition=FormStartPosition.CenterScreen;Font=new Font("Segoe UI",10);BackColor=bg;ForeColor=ink;
        var top=new Panel{Dock=DockStyle.Top,Height=78,BackColor=ink,Padding=new Padding(20,12,16,8)};
        var logo=new Label{Text="REALTYPOCKET",Font=new Font("Segoe UI",19,FontStyle.Bold),ForeColor=Color.White,AutoSize=true,Location=new Point(20,10)};
        var sub=new Label{Text="Личный архив объектов  •  Данные на вашем компьютере",ForeColor=Color.Gainsboro,AutoSize=true,Location=new Point(22,46)};top.Controls.Add(logo);top.Controls.Add(sub);
        var work=new SplitContainer{Dock=DockStyle.Fill,SplitterWidth=7,FixedPanel=FixedPanel.None,BackColor=Color.Silver};
        work.Size=new Size(1100,680);work.SplitterDistance=510;work.Panel1MinSize=360;work.Panel2MinSize=380;
        var left=new Panel{Dock=DockStyle.Fill,BackColor=bg,Padding=new Padding(16,12,12,12)};
        var controls=new TableLayoutPanel{Dock=DockStyle.Top,Height=112,ColumnCount=2,RowCount=3}; controls.RowStyles.Add(new RowStyle(SizeType.Absolute,34));controls.RowStyles.Add(new RowStyle(SizeType.Absolute,36));controls.RowStyles.Add(new RowStyle(SizeType.Absolute,40));controls.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,60));controls.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,40));
        var heading=new Label{Text="МОИ ОБЪЕКТЫ",AutoSize=true,Font=new Font("Segoe UI",14,FontStyle.Bold),Dock=DockStyle.Fill};controls.Controls.Add(heading,0,0);controls.Controls.Add(count,1,0);count.Dock=DockStyle.Fill;count.TextAlign=ContentAlignment.MiddleRight;
        search.Dock=DockStyle.Fill;var help=new ToolTip();help.SetToolTip(search,"Поиск по названию, ЖК, адресу, цене, ссылке и заметкам");controls.Controls.Add(search,0,1);filter.Dock=DockStyle.Fill;filter.DropDownStyle=ComboBoxStyle.DropDownList;filter.Items.AddRange(new object[]{"Все","Новый","Рассматриваю","Избранное","Архив"});filter.SelectedIndex=0;controls.Controls.Add(filter,1,1);
        MakeButton(create,"+ Новый объект",true);controls.Controls.Add(create,0,2);var export=new Button();MakeButton(export,"Резервная копия",false);controls.Controls.Add(export,1,2);
        grid.Dock=DockStyle.Fill;grid.BackgroundColor=Color.White;grid.BorderStyle=BorderStyle.None;grid.ReadOnly=true;grid.AllowUserToAddRows=false;grid.AllowUserToDeleteRows=false;grid.RowHeadersVisible=false;grid.SelectionMode=DataGridViewSelectionMode.FullRowSelect;grid.MultiSelect=false;grid.AutoSizeRowsMode=DataGridViewAutoSizeRowsMode.AllCells;grid.AutoSizeColumnsMode=DataGridViewAutoSizeColumnsMode.Fill;grid.DefaultCellStyle.WrapMode=DataGridViewTriState.True;grid.DefaultCellStyle.SelectionBackColor=Color.FromArgb(213,239,235);grid.DefaultCellStyle.SelectionForeColor=ink;grid.ColumnHeadersDefaultCellStyle.BackColor=Color.FromArgb(229,234,240);grid.EnableHeadersVisualStyles=false;
        grid.Columns.Add("title","Объект / ЖК");grid.Columns.Add("price","Цена");grid.Columns.Add("status","Статус");grid.Columns[0].FillWeight=54;grid.Columns[1].FillWeight=24;grid.Columns[2].FillWeight=22;
        left.Controls.Add(grid);left.Controls.Add(controls);work.Panel1.Controls.Add(left);
        var right=new Panel{Dock=DockStyle.Fill,BackColor=Color.White,Padding=new Padding(14)};var form=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,ColumnCount=2,Padding=new Padding(2)};form.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,32));form.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,68));
        var scroller=new Panel{Dock=DockStyle.Fill,AutoScroll=true,BackColor=Color.White};scroller.Controls.Add(form);
        AddText(form,"КАРТОЧКА ОБЪЕКТА",new Font("Segoe UI",14,FontStyle.Bold));
        var urlRow=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=2,AutoSize=true};urlRow.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));urlRow.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,102));link.Dock=DockStyle.Fill;MakeButton(fetch,"Импорт",true);urlRow.Controls.Add(link,0,0);urlRow.Controls.Add(fetch,1,0);AddRow(form,"Ссылка",urlRow);
        AddRow(form,"Название *",title);AddRow(form,"ЖК",complex);AddRow(form,"Адрес",address);AddRow(form,"Цена",price);AddRow(form,"Площадь, м²",area);AddRow(form,"Комнаты",rooms);
        status.DropDownStyle=ComboBoxStyle.DropDownList;status.Items.AddRange(new object[]{"Новый","Рассматриваю","Избранное","Архив"});AddRow(form,"Статус",status);
        notes.Multiline=true;notes.ScrollBars=ScrollBars.Vertical;notes.Height=70;AddRow(form,"Мои заметки",notes);desc.Multiline=true;desc.ScrollBars=ScrollBars.Vertical;desc.Height=64;AddRow(form,"Описание",desc);
        var photoBox=new TableLayoutPanel{Dock=DockStyle.Fill,AutoSize=true,RowCount=2,ColumnCount=2};photoBox.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,50));photoBox.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,50));picture.Height=135;picture.Dock=DockStyle.Fill;picture.SizeMode=PictureBoxSizeMode.Zoom;picture.BackColor=bg;photoBox.Controls.Add(picture,0,0);photoBox.SetColumnSpan(picture,2);var pick=new Button();MakeButton(pick,"Выбрать фото",false);var clear=new Button();MakeButton(clear,"Убрать фото",false);photoBox.Controls.Add(pick,0,1);photoBox.Controls.Add(clear,1,1);AddRow(form,"Фото",photoBox);
        var actions=new TableLayoutPanel{Dock=DockStyle.Bottom,Height=47,ColumnCount=3};for(int i=0;i<3;i++)actions.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,33.33f));MakeButton(save,"Сохранить",true);var open=new Button();MakeButton(open,"Открыть ссылку",false);MakeButton(remove,"Удалить",false);actions.Controls.Add(save,0,0);actions.Controls.Add(open,1,0);actions.Controls.Add(remove,2,0);
        message.Dock=DockStyle.Bottom;message.Height=50;message.Foreground();message.Text="Добавьте ссылку или заполните карточку вручную.";right.Controls.Add(scroller);right.Controls.Add(message);right.Controls.Add(actions);work.Panel2.Controls.Add(right);Controls.Add(work);Controls.Add(top);
        Shown+=delegate{work.SplitterDistance=Math.Max(360,Math.Min(work.Width-380,(int)(work.Width*.47)));};
        search.TextChanged+=delegate{RefreshList();};filter.SelectedIndexChanged+=delegate{RefreshList();};
        grid.CellClick+=delegate(object sender,DataGridViewCellEventArgs ev){if(!loading&&!busy&&ev.RowIndex>=0&&grid.Rows[ev.RowIndex].Tag is Entry)TrySelect((Entry)grid.Rows[ev.RowIndex].Tag);};grid.KeyUp+=delegate(object sender,KeyEventArgs ev){if(!loading&&!busy&&grid.CurrentRow!=null&&grid.CurrentRow.Tag is Entry&&(ev.KeyCode==Keys.Up||ev.KeyCode==Keys.Down||ev.KeyCode==Keys.Enter))TrySelect((Entry)grid.CurrentRow.Tag);};
        create.Click+=delegate{NewEntry();};save.Click+=delegate{SaveEntry();};remove.Click+=delegate{DeleteEntry();};open.Click+=delegate{if(Data.Key(link.Text)!="")try{Process.Start(link.Text.Trim());}catch(Exception ex){Tell(ex.Message);}else Tell("Введите действительную ссылку.");};
        fetch.Click+=async delegate{await Import();};export.Click+=delegate{Export();};pick.Click+=delegate{PickPhoto();};clear.Click+=delegate{SetPhoto("");};
        FormClosing+=delegate(object sender,FormClosingEventArgs ev){if(busy){ev.Cancel=true;Tell("Дождитесь окончания импорта.");}else if(!ConfirmDiscard())ev.Cancel=true;};
        RefreshList();NewEntry();
    }
    void MakeButton(Button b,string text,bool primary){b.Text=text;b.Dock=DockStyle.Fill;b.AutoSize=true;b.MinimumSize=new Size(0,31);b.FlatStyle=FlatStyle.Flat;b.FlatAppearance.BorderColor=primary?accent:Color.FromArgb(200,211,219);b.BackColor=primary?accent:Color.White;b.ForeColor=primary?Color.White:ink;b.Margin=new Padding(3);}
    void AddText(TableLayoutPanel p,string s,Font font){int i=p.RowCount;p.RowCount++;var l=new Label{Text=s,Font=font,AutoSize=true,Margin=new Padding(0,10,0,10),Dock=DockStyle.Fill};p.Controls.Add(l,0,i);p.SetColumnSpan(l,2);}
    void AddRow(TableLayoutPanel p,string s,Control c){int i=p.RowCount;p.RowCount++;p.RowStyles.Add(new RowStyle(SizeType.AutoSize));var l=new Label{Text=s,AutoSize=true,Anchor=AnchorStyles.Left,Margin=new Padding(0,7,3,7)};c.Dock=DockStyle.Fill;c.Margin=new Padding(3,4,0,4);p.Controls.Add(l,0,i);p.Controls.Add(c,1,i);}
    void Tell(string s){message.Text=s;}
    void RefreshList(){loading=true;grid.Rows.Clear();foreach(var e in items.Where(x=>Data.Matches(x,search.Text,Convert.ToString(filter.SelectedItem))).OrderByDescending(x=>x.Updated)){int i=grid.Rows.Add(e.Title+(String.IsNullOrEmpty(e.Complex)?"":"\n"+e.Complex),e.Price,e.Status);grid.Rows[i].Tag=e;if(current!=null&&current.Id==e.Id)grid.Rows[i].Selected=true;}grid.ClearSelection();count.Text=grid.Rows.Count+" из "+items.Count;loading=false;}
    void SetPhoto(string value){photo=value??"";if(picture.Image!=null){picture.Image.Dispose();picture.Image=null;}if(photo!="")try{using(var m=new MemoryStream(Convert.FromBase64String(photo)))using(var image=System.Drawing.Image.FromStream(m)){picture.Image=new Bitmap(image);}}catch(Exception){photo="";}}
    void SelectEntry(Entry e){current=e;title.Text=e.Title;link.Text=e.Link;complex.Text=e.Complex;address.Text=e.Address;price.Text=e.Price;area.Text=e.Area;rooms.Text=e.Rooms;notes.Text=e.Notes;desc.Text=e.Description;status.SelectedItem=e.Status;if(status.SelectedIndex<0)status.SelectedIndex=0;SetPhoto(e.Photo);Tell("Карточка открыта. Сохраните изменения перед переходом.");}
    bool Dirty(){return current!=null && (title.Text!=(current.Title??"")||link.Text!=(current.Link??"")||complex.Text!=(current.Complex??"")||address.Text!=(current.Address??"")||price.Text!=(current.Price??"")||area.Text!=(current.Area??"")||rooms.Text!=(current.Rooms??"")||notes.Text!=(current.Notes??"")||desc.Text!=(current.Description??"")||photo!=(current.Photo??"")||Convert.ToString(status.SelectedItem)!=(current.Status??"Новый"));}
    bool ConfirmDiscard(){return !Dirty() || MessageBox.Show("Есть несохранённые изменения. Продолжить без сохранения?","RealtyPocket",MessageBoxButtons.YesNo,MessageBoxIcon.Question)==DialogResult.Yes;}
    void TrySelect(Entry e){if(current!=null&&current.Id==e.Id)return;if(ConfirmDiscard())SelectEntry(e);else grid.ClearSelection();}
    void NewEntry(){if(busy||!ConfirmDiscard())return;SelectEntry(new Entry{Id=Guid.NewGuid().ToString("N"),Status="Новый"});grid.ClearSelection();Tell("Вставьте ссылку для импорта или заполните вручную.");}
    void SaveEntry(){if(busy)return;if(String.IsNullOrWhiteSpace(title.Text)){Tell("Укажите название объекта.");return;}if(link.Text.Trim()!=""&&Data.Key(link.Text.Trim())==""){Tell("Укажите действительную HTTP/HTTPS-ссылку или оставьте поле пустым.");return;}
        var key=Data.Key(link.Text.Trim());if(key!=""&&items.Any(e=>e.Id!=current.Id&&Data.Key(e.Link)==key)){Tell("Такая ссылка уже сохранена. Найдите объект в каталоге.");return;}
        var e2=new Entry{Id=current.Id,Title=title.Text.Trim(),Link=link.Text.Trim(),Complex=complex.Text.Trim(),Address=address.Text.Trim(),Price=price.Text.Trim(),Area=area.Text.Trim(),Rooms=rooms.Text.Trim(),Notes=notes.Text,Description=desc.Text,Photo=photo,Status=Convert.ToString(status.SelectedItem),Updated=DateTime.UtcNow.ToString("o")};
        var next=items.Where(e=>e.Id!=e2.Id).ToList();next.Add(e2);try{Data.Save(path,next);items=next;current=e2;RefreshList();Tell("Объект сохранён.");}catch(Exception ex){Tell("Не удалось сохранить: "+ex.Message);}
    }
    void DeleteEntry(){if(busy||!items.Any(e=>e.Id==current.Id)){Tell("Сначала выберите сохранённый объект.");return;}if(MessageBox.Show("Удалить этот объект из каталога?","Удаление",MessageBoxButtons.YesNo,MessageBoxIcon.Question)!=DialogResult.Yes)return;
        var next=items.Where(e=>e.Id!=current.Id).ToList();try{Data.Save(path,next);items=next;current=null;RefreshList();NewEntry();Tell("Объект удалён.");}catch(Exception ex){Tell(ex.Message);}
    }
    async Task Import(){if(busy)return;string url=link.Text.Trim(),key=Data.Key(url);if(key==""){Tell("Введите действительную HTTP/HTTPS-ссылку.");return;}var existing=items.FirstOrDefault(x=>Data.Key(x.Link)==key);if(existing!=null&&existing.Id!=current.Id){if(ConfirmDiscard()){SelectEntry(existing);Tell("Этот объект уже в каталоге.");}return;}
        busy=true;fetch.Enabled=save.Enabled=create.Enabled=remove.Enabled=grid.Enabled=false;Tell("Загружаю страницу…");try{var r=await Task.Run(()=>Importer.Fetch(url));var e=r.Entry;
            if(!String.IsNullOrWhiteSpace(e.Title))title.Text=e.Title;if(!String.IsNullOrWhiteSpace(e.Address))address.Text=e.Address;if(!String.IsNullOrWhiteSpace(e.Price))price.Text=e.Price;if(!String.IsNullOrWhiteSpace(e.Area))area.Text=e.Area;if(!String.IsNullOrWhiteSpace(e.Rooms))rooms.Text=e.Rooms;if(!String.IsNullOrWhiteSpace(e.Description))desc.Text=e.Description;if(!String.IsNullOrWhiteSpace(e.Photo))SetPhoto(e.Photo);
            Tell("Проверьте извлечённые данные и заполните пропуски. Нажмите «Сохранить».");}
        catch(Exception ex){Tell("Не удалось получить данные. Ссылка сохранится при ручном заполнении. "+ex.Message);}
        finally{busy=false;fetch.Enabled=save.Enabled=create.Enabled=remove.Enabled=grid.Enabled=true;}
    }
    void PickPhoto(){if(busy)return;using(var d=new OpenFileDialog{Filter="Изображения|*.jpg;*.jpeg;*.png;*.bmp;*.gif"})if(d.ShowDialog()==DialogResult.OK)try{if(new FileInfo(d.FileName).Length>12*1024*1024)throw new IOException("Максимум 12 МБ.");SetPhoto(Importer.Thumbnail(File.ReadAllBytes(d.FileName)));Tell("Фото прикреплено. Сохраните карточку.");}catch(Exception ex){Tell(ex.Message);}}
    public void Exercise(){title.Text="Тест интерфейса";link.Text="https://example.com/ui";complex.Text="Тестовый ЖК";notes.Text="Заметка проверки";SaveEntry();if(!Data.Load(path).Any(x=>x.Title=="Тест интерфейса"))throw new Exception("FAIL: UI Save");search.Text="Заметка проверки";if(grid.Rows.Count!=1)throw new Exception("FAIL: UI search");filter.SelectedItem="Архив";if(grid.Rows.Count!=0)throw new Exception("FAIL: UI filter");filter.SelectedItem="Все";notes.Text="Изменено";SaveEntry();if(!Data.Load(path).Any(x=>x.Notes=="Изменено"))throw new Exception("FAIL: UI edit");}
    void Export(){using(var d=new SaveFileDialog{Filter="Резервная копия JSON|*.json",FileName="realtypocket-backup-"+DateTime.Now.ToString("yyyy-MM-dd")+".json"})if(d.ShowDialog()==DialogResult.OK)try{if(String.Equals(Path.GetFullPath(d.FileName),Path.GetFullPath(path),StringComparison.OrdinalIgnoreCase)){Tell("Выберите отдельный файл для копии.");return;}File.WriteAllText(d.FileName,Data.Json().Serialize(items),new UTF8Encoding(false));Tell("Резервная копия создана.");}catch(Exception ex){Tell(ex.Message);}}
}
static class LabelStyle {public static void Foreground(this Label l){l.ForeColor=Color.FromArgb(33,88,84);l.AutoEllipsis=false;l.Padding=new Padding(4);}}
static class Program {
    [STAThread] static int Main(string[] args) {
        Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
        if(args.Length>0&&args[0]=="--self-test")return SelfTest();
        if(args.Length==2&&args[0]=="--check-link"){try{var r=Importer.Fetch(args[1]);File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"IMPORT-RESULT.txt"),"Title: "+(!String.IsNullOrEmpty(r.Entry.Title))+"; description: "+(!String.IsNullOrEmpty(r.Entry.Description))+"; price: "+(!String.IsNullOrEmpty(r.Entry.Price))+"; photo: "+(!String.IsNullOrEmpty(r.Entry.Photo)),Encoding.UTF8);return 0;}catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"IMPORT-RESULT.txt"),ex.Message,Encoding.UTF8);return 1;}}
        string path=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"RealtyPocket","catalog.json");
        try{Application.Run(new MainForm(path));return 0;}catch(Exception ex){MessageBox.Show("Не удалось открыть каталог. База не изменена.\n"+ex.Message,"RealtyPocket",MessageBoxButtons.OK,MessageBoxIcon.Error);return 1;}
    }
    static void Check(bool t,string what){if(!t)throw new Exception("FAIL: "+what);}
    static int SelfTest(){
        string temp=Path.Combine(Path.GetTempPath(),"RealtyPocket-test-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(temp);string path=Path.Combine(temp,"catalog.json");
        try{
            string html="<html><head><title>Страница</title><meta property='og:title' content='Квартира &amp; ЖК'><meta content='/pic.png' property='og:image'><script type='application/ld+json'>{\"@type\":\"Apartment\",\"name\":\"Квартира тест\",\"address\":{\"addressLocality\":\"Москва\",\"streetAddress\":\"Тестовая 1\"},\"offers\":{\"price\":12345678},\"floorSize\":{\"value\":52},\"numberOfRooms\":2}</script></head></html>";
            var r=Importer.Parse(html,"https://example.com/flat");Check(r.Entry.Title=="Квартира тест","title");Check(r.Entry.Price=="12345678"&&r.Entry.Area=="52"&&r.Entry.Rooms=="2","structured facts");Check(r.Entry.Address=="Москва, Тестовая 1","address");Check(r.ImageUrl=="https://example.com/pic.png","image");
            var fallback=Importer.Parse("<title>Объявление &amp; тест</title>","https://example.com");Check(fallback.Entry.Title=="Объявление & тест"&&String.IsNullOrEmpty(fallback.Entry.Price),"no invented price");
            Check(Data.Key("javascript:alert(1)")=="","reject unsafe link");Check(Data.Key("https://example.com/flat/#details")==Data.Key("https://example.com/flat"),"canonical duplicate");
            var e=r.Entry;e.Id="one";e.Status="Избранное";e.Notes="метро рядом";e.Updated=DateTime.UtcNow.ToString("o");Data.Save(path,new List<Entry>{e});var entries=Data.Load(path);Check(entries.Count==1&&entries[0].Title==e.Title,"persist reload");Check(Data.Matches(entries[0],"метро Москва","Избранное")&&!Data.Matches(entries[0],"метро","Архив"),"search and status filter");
            entries[0].Notes="новые заметки";Data.Save(path,entries);Check(Data.Load(path)[0].Notes=="новые заметки"&&File.Exists(path+".bak"),"edit and backup");
            using(var img=new Bitmap(12,12))using(var m=new MemoryStream()){img.Save(m,System.Drawing.Imaging.ImageFormat.Png);Check(Importer.Thumbnail(m.ToArray()).Length>20,"photo");}
            using(var window=new MainForm(path)){window.CreateControl();Check(window.Controls.Count>0,"form construction");window.Exercise();}
            Data.Save(path,new List<Entry>());Check(Data.Load(path).Count==0,"delete persist");File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"TEST-RESULT.txt"),"PASS: parsing, missing fields, link validation, deduplication key, persistence, search, backup, image, form construction, UI save/search/filter/edit, deletion.",Encoding.UTF8);return 0;
        }catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"TEST-RESULT.txt"),ex.ToString(),Encoding.UTF8);return 1;}
        finally{foreach(var f in Directory.GetFiles(temp))File.Delete(f);Directory.Delete(temp);}
    }
}
}
