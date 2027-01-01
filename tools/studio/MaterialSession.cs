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
using Avalon = ICSharpCode.AvalonEdit;
partial class Studio {
 sealed class Snapshot {
  public BitmapSource Image;
  public string Info;
 }
 sealed class MaterialSession:IDisposable {
  readonly Compiler compiler;
  Process worker;
  readonly Dictionary<string,int> cache=new Dictionary<string,int>();
  int revision;
  string current;
  int active;
  volatile bool closed;
  public MaterialSession(Compiler source){compiler=source;}
  void Start(){
   var p=compiler.ProjectData;
   var info=Setup(p.Binary(p.Preview),"--material 1070 "+compiler.Entry.Pose,compiler.Root,compiler.Root);
   info.EnvironmentVariables["ARQ_STUDIO_ASSETS"]=p.Assets;
   info.EnvironmentVariables["PATH"]=p.Assets+@"\amd;"+info.EnvironmentVariables["PATH"];
   worker=Process.Start(info);active=0;
   worker.ErrorDataReceived+=(s,e)=>{if(!String.IsNullOrEmpty(e.Data))File.AppendAllText(compiler.Root+"/runtime.log",e.Data+"\n");};
   worker.BeginErrorReadLine();
  }
  public Snapshot Render(Look state,int shape,double yaw,double pitch,int samples){
   if(closed)throw new ObjectDisposedException("Preview");
   bool parameters=state.Draft=="";
   string note;string frag=compiler.Generate(state,out note,parameters);
   string key=shape+" "+String.Join(",",state.Maps.OrderBy(k=>k.Key))+"\n"+frag;
   int rev=active;
   if(!Alive(worker)||key!=current){
    if(!cache.TryGetValue(key,out rev)){
     rev=++revision;compiler.Compile(state,shape,rev,parameters);
     if(cache.Count>=24)cache.Clear();cache[key]=rev;
    }
   }
   if(closed)throw new ObjectDisposedException("Preview");
   if(!Alive(worker))Start();
   string command=rev+" "+state.Slot+" "+compiler.Entry.Stage+" "+String.Join(" ",new[]{yaw,pitch,state.Background,state.Sun,state.Haze}.Select(Wires.Num));
   if(parameters)command+=" "+String.Join(" ",state.Color.Concat(new[]{state.Scalar}).Select(Wires.Num));
   double cpu=0,gpu=0,wall=0;
   for(int i=samples>1?-1:0;i<samples;i++){
    Send(worker,command);
    while(true){
     var read=worker.StandardOutput.ReadLineAsync();
     if(!read.Wait(active==0?90000:30000)){End(worker);throw new IOException("Preview timed out");}
     string line=read.Result;
     if(line==null)throw new IOException("Preview stopped. See "+compiler.Root);
     if(line.StartsWith("#failed"))throw new IOException(line);
     if(!line.StartsWith("#frame ")){File.AppendAllText(compiler.Root+"/runtime.log",line+"\n");continue;}
     string[] r=line.Split(' ');
     if(parameters&&(r.Length<6||r[5]!="params1"))throw new IOException("Old preview adapter. Use Project > Rebuild preview.");
     if(r[1]!=rev.ToString())throw new IOException("Unexpected frame revision");
     if(i>=0){cpu+=double.Parse(r[2],CultureInfo.InvariantCulture);gpu+=double.Parse(r[3],CultureInfo.InvariantCulture);wall+=double.Parse(r[4],CultureInfo.InvariantCulture);}
     break;
    }
   }
   active=rev;current=key;
   byte[] pixels=File.ReadAllBytes(compiler.Root+"/frame.rgba");
   if(pixels.Length!=1920*1080*4)throw new InvalidDataException("Expected 1080p");
   for(int i=0;i<pixels.Length;i+=4){byte r=pixels[i];pixels[i]=pixels[i+2];pixels[i+2]=r;}
   var bmp=BitmapSource.Create(1920,1080,96,96,PixelFormats.Bgr32,null,pixels,7680);bmp.Freeze();
   return new Snapshot{Image=bmp,Info=String.Format(CultureInfo.InvariantCulture,"CPU {0:F2} ms   GPU {1:F2} ms   {2:F1} FPS   ·   {3}",cpu/samples,gpu/samples,1000*samples/wall,note)};
  }
  public void Dispose(){
   closed=true;var p=worker;if(Alive(p)){Send(p,"quit");Task.Run(()=>{if(!p.WaitForExit(6000))End(p);});}
  }
 }
}
