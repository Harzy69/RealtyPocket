using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Drawing.Drawing2D;
using System.Drawing.Text;
using System.IO;
using System.Collections.Generic;
class IconMaker {
    static Bitmap Draw(int size){
        var b=new Bitmap(size,size,PixelFormat.Format32bppArgb);
        using(var g=Graphics.FromImage(b)){g.Clear(Color.Transparent);g.SmoothingMode=SmoothingMode.AntiAlias;g.TextRenderingHint=TextRenderingHint.AntiAliasGridFit;float pad=size*.03f,r=size*.22f,d=r*2;var rc=new RectangleF(pad,pad,size-2*pad,size-2*pad);
        using(var path=new GraphicsPath()){path.AddArc(rc.X,rc.Y,d,d,180,90);path.AddArc(rc.Right-d,rc.Y,d,d,270,90);path.AddArc(rc.Right-d,rc.Bottom-d,d,d,0,90);path.AddArc(rc.X,rc.Bottom-d,d,d,90,90);path.CloseFigure();using(var brush=new SolidBrush(ColorTranslator.FromHtml("#2563EB")))g.FillPath(brush,path);}
        using(var font=new Font("Segoe UI",size*.42f,FontStyle.Bold,GraphicsUnit.Pixel))using(var format=new StringFormat{Alignment=StringAlignment.Center,LineAlignment=StringAlignment.Center})using(var brush=new SolidBrush(Color.White)){g.DrawString("RP",font,brush,new RectangleF(0,0,size,size),format);}
        }return b;
    }
    static void Main(string[] args){string dir=args.Length>0?args[0]:"assets";Directory.CreateDirectory(dir);int[] sizes={16,24,32,48,64,128,256};var pngs=new List<byte[]>();foreach(int size in sizes)using(var b=Draw(size))using(var ms=new MemoryStream()){b.Save(ms,ImageFormat.Png);pngs.Add(ms.ToArray());if(size==256)b.Save(Path.Combine(dir,"icon.png"),ImageFormat.Png);}
        using(var w=new BinaryWriter(File.Create(Path.Combine(dir,"app.ico")))){w.Write((ushort)0);w.Write((ushort)1);w.Write((ushort)sizes.Length);int off=6+16*sizes.Length;for(int i=0;i<sizes.Length;i++){w.Write((byte)(sizes[i]==256?0:sizes[i]));w.Write((byte)(sizes[i]==256?0:sizes[i]));w.Write((byte)0);w.Write((byte)0);w.Write((ushort)1);w.Write((ushort)32);w.Write(pngs[i].Length);w.Write(off);off+=pngs[i].Length;}foreach(var p in pngs)w.Write(p);}
    }
}