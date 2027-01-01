using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using System.Text.RegularExpressions;
using System.Globalization;
using System.Web.Script.Serialization;
using Forms = System.Windows.Forms;

using V3 = System.Windows.Media.Media3D.Vector3D;

sealed class SurfaceEntry {
 public string Source {get;set;}
 public string Pipeline {get;set;}
 public int Slot {get;set;}
 public string Stage {get;set;}
 public string Title {get;set;}
 public string RGB {get;set;}
 public string Scalar {get;set;}
 public double Default {get;set;}
 public string Anchor {get;set;}
 public int[] Locked {get;set;}
 public string Label {get;set;}
 public string Pose {get;set;}
}
sealed class MaterialArchive {
 public class Tex {public int W,H,Layers,Offset,Format;}
 public class Slot {public string Name; public int[] Maps=new int[12],Samplers=new int[12]; public int Block;}
 public class Mesh {public int Slot,Vertex,First,Count;}
 public List<Tex> Images=new List<Tex>();
 public List<Slot> Slots=new List<Slot>();
 public List<Mesh> Models=new List<Mesh>();
 byte[] data;
 int vertices,indices,nv,ni;
 public MaterialArchive(string file){
  data=File.ReadAllBytes(file);
  using(var r=new BinaryReader(new MemoryStream(data))){
   var b=r.BaseStream;
   Func<int,int> size=max=>{int v=r.ReadInt32();if(v<0||v>max)throw new InvalidDataException("Invalid package size");return v;};
   if(r.ReadInt32()!=0x1257)throw new InvalidDataException("Expected assets.vk 0x1257");
   b.Position=60;
   for(int n=size(4096);n>0;n--){
    var im=new Tex{W=size(16384),H=size(16384),Format=size(16)};
    size(32);im.Layers=size(2048);int len=size(data.Length);
    im.Offset=(int)b.Position;Images.Add(im);b.Position+=len;
    if(im.Format==5 && (long)im.W*im.H*4>len)throw new InvalidDataException("Short texture");
   }
   for(int n=size(4096);n>0;n--){
    var s=new Slot{Name=Encoding.UTF8.GetString(r.ReadBytes(32)).TrimEnd('\0'),Block=(int)b.Position};
    b.Position+=2048;
    for(int j=0;j<12;j++){s.Maps[j]=size(65535);s.Samplers[j]=size(8);}
    Slots.Add(s);
   }
   nv=size(data.Length/64);vertices=(int)b.Position;b.Position+=nv*64;
   ni=size(data.Length/4);indices=(int)b.Position;b.Position+=ni*4;
   for(int n=size(16384);n>0;n--){
    var m=new Mesh{Slot=size(Slots.Count-1)};
    b.Position+=12;m.Vertex=r.ReadInt32();m.First=size(ni);m.Count=size(ni);
    if(m.First+m.Count>ni)throw new InvalidDataException("Invalid index range");
    Models.Add(m);b.Position+=48;
   }
   if(b.Position!=b.Length)throw new InvalidDataException("Unknown package tail");
  }
 }
 public byte[] Record(int index){return new ArraySegment<byte>(data,Slots[index].Block-32,2176).ToArray();}
 public string Stage(int index){
  var slot=Slots[index];Func<int,bool> flag=n=>data[slot.Block+n]!=0;
  if(slot.Name!="meadow"||flag(576))return slot.Name;
  return !flag(544)?"ground":flag(704)?"finegrass":flag(768)?"fargrass":"lawn";
 }
 public BitmapSource Thumbnail(int id){
  var img=Images[id];if(img.Format!=5)return null;
  var rgba=new byte[img.W*img.H*4];Array.Copy(data,img.Offset,rgba,0,rgba.Length);
  for(int i=0;i<rgba.Length;i+=4){var a=rgba[i];rgba[i]=rgba[i+2];rgba[i+2]=a;rgba[i+3]=255;}
  var result=BitmapSource.Create(img.W,img.H,96,96,PixelFormats.Bgr32,null,rgba,img.W*4);result.Freeze();return result;
 }
 public string Fields(int slot,string file){
  if(!File.Exists(file))return "";
  var root=new JavaScriptSerializer().Deserialize<Dictionary<string,Layout>>(File.ReadAllText(file));
  var s=Slots[slot];Layout info;
  if(!root.TryGetValue(s.Name,out info))return "";
  int offset=0;var text=new StringBuilder();
  foreach(object[] v in info.vars){
   if(offset>2032)break;
   var values=Enumerable.Range(0,4).Select(k=>BitConverter.ToSingle(data,s.Block+offset+k*4).ToString("G4"));
   text.AppendLine("+"+offset+"  "+v[0]+"   "+String.Join("  ",values));offset+=16*(Convert.ToInt32(v[1])+1);
  }
  return text.ToString();
 }
 public class Layout{public object[][] vars{get;set;}}
 // Interleaved position, normal, color, UV, UV2 and custom bytes match ARQ's 64-byte stride.
 public byte[] Geometry(int shape){
  if(shape==-3)return new byte[0];
  using(var mem=new MemoryStream())using(var w=new BinaryWriter(mem)){
   Action<V3,V3,double,double> emit=(v,n,u,t)=>{
    foreach(double f in new[]{v.X,v.Y,v.Z,n.X,n.Y,n.Z,1,1,1,1,u,t,0,0,0,0})w.Write((float)f);
   };
   if(shape>=0){
    var m=Models[shape];if(m.Count>300000||m.Count<3)throw new InvalidDataException("Model too large or empty");
    double[] lo={1e20,1e20,1e20},hi={-1e20,-1e20,-1e20};
    var points=new int[m.Count];
    for(int i=0;i<m.Count;i++){
     long index=(long)m.Vertex+BitConverter.ToUInt32(data,indices+4*(i+m.First));
     if(index<0||index>=nv)throw new InvalidDataException("Bad vertex index");
     int start=points[i]=vertices+64*(int)index;
     for(int k=0;k<3;k++){
      float x=BitConverter.ToSingle(data,start+k*4);lo[k]=Math.Min(x,lo[k]);hi[k]=Math.Max(x,hi[k]);
     }
    }
    double size=hi.Zip(lo,(x,y)=>x-y).Max();
    if(!(size>0))throw new InvalidDataException("No static positions");
    foreach(int start in points){
     for(int k=0;k<3;k++)w.Write((float)((2*BitConverter.ToSingle(data,start+k*4)-lo[k]-hi[k])/size));
     w.Write(data,start+12,52);
    }
   }else{
    bool ball=shape==-1;int steps=ball?32:1;
    for(int axis=0;axis<3;axis++)for(int sign=-1;sign<=1;sign+=2)
    for(int x=0;x<steps;x++)for(int y=0;y<steps;y++)foreach(int corner in new[]{0,1,3,0,3,2}){
     double u=(x+(corner&1))/(double)steps,t=(y+(corner>>1))/(double)steps;
     var a=new double[3];a[axis]=sign;a[(axis+1)%3]=u*2-1;a[(axis+2)%3]=t*2-1;
     var v=new V3(a[0],a[1],a[2]);var n=v;
     if(ball){v.Normalize();n=v;u=.5+Math.Atan2(v.X,v.Z)/(2*Math.PI);t=.5-Math.Asin(v.Y)/Math.PI;}
     else {v*=.69;n=new V3(axis==0?sign:0,axis==1?sign:0,axis==2?sign:0);}
     emit(v,n,u,t);
    }
   }
   return mem.ToArray();
  }
 }
}
