using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Text;
using System.Web.Script.Serialization;

partial class Studio {
 sealed class Assignment {
  public int Format {get;set;}
  public Dictionary<string,string> Slots {get;set;}
 }
 sealed class Instance {
  public int Format {get;set;}
  public string Definition {get;set;}
  public double[] Color {get;set;}
  public double Scalar {get;set;}
  public Dictionary<string,int> Maps {get;set;}
  public double Sun {get;set;}
  public double Haze {get;set;}
  public double Background {get;set;}
 }
 static string Reference(string root,string name,params string[] extensions){
  if(String.IsNullOrEmpty(name)||name.IndexOfAny(Path.GetInvalidFileNameChars())>=0||!extensions.Contains(Path.GetExtension(name)))
   throw new InvalidDataException("Expected a material resource in this project");
  return Project.Local(root,name);
 }
 static string ResourceText(string file){
  if(new FileInfo(file).Length>2097152)throw new IOException("Material too large");
  return File.ReadAllText(file,Utf);
 }
 static Assignment Bindings(string root){
  string file=Project.Local(root,"assignments.json");
  if(!File.Exists(file))return new Assignment{Format=1,Slots=new Dictionary<string,string>()};
  var data=new JavaScriptSerializer().Deserialize<Assignment>(ResourceText(file));
  if(data.Format!=1||data.Slots==null)throw new InvalidDataException("Unsupported assignments");
  foreach(var pair in data.Slots){
   int id;
   if(!int.TryParse(pair.Key,out id)||id<0||id.ToString()!=pair.Key)throw new InvalidDataException("Invalid material slot");
   Reference(root,pair.Value,".arqinst",".arqdef",".arqmat");
  }
  return data;
 }
 static Look ResolveLook(string root,string file){
  var json=ResourceText(Project.Local(root,file));
  if(!file.EndsWith(".arqinst"))return Look.Decode(json);
  var v=new JavaScriptSerializer().Deserialize<Instance>(json);
  if(v.Format!=1)throw new InvalidDataException("Unsupported instance");
  var doc=Look.Decode(ResourceText(Reference(root,v.Definition,".arqdef")));
  doc.Color=v.Color;doc.Scalar=v.Scalar;doc.Maps=v.Maps;
  doc.Sun=v.Sun;doc.Haze=v.Haze;doc.Background=v.Background;
  return doc;
 }
 static string SerializeLook(Look doc,string definition){
  if(definition==null)return doc.Encode();
  return new JavaScriptSerializer().Serialize(new Instance{Format=1,Definition=definition,Color=doc.Color,Scalar=doc.Scalar,Maps=doc.Maps,Sun=doc.Sun,Haze=doc.Haze,Background=doc.Background});
 }
 static void AtomicWrite(string file,string work,byte[] data){
  string temp=Path.Combine(work,Guid.NewGuid()+".new");
  File.WriteAllBytes(temp,data);
  if(File.Exists(file))File.Replace(temp,file,null);else File.Move(temp,file);
 }
 static void Bind(string root,string work,int slot,string name){
  var data=Bindings(root);
  if(name==null)data.Slots.Remove(slot.ToString());
  else {
   var file=Reference(root,name,".arqinst",".arqdef",".arqmat");
   var doc=ResolveLook(root,file);
   if(doc.Slot!=slot||doc.Format!=1||doc.Draft!="")throw new InvalidDataException("Expected a matching graph without custom fragment code");
   data.Slots[slot.ToString()]=name;
  }
  AtomicWrite(Project.Local(root,"assignments.json"),work,Utf.GetBytes(new JavaScriptSerializer().Serialize(data)+"\n"));
 }

 static uint Checksum(byte[] bytes){
  uint hash=2166136261;
  foreach(byte b in bytes)hash=unchecked((hash^b)*16777619);
  return hash;
 }
 static byte[] CookFragment(Compiler c,Look doc){
  string note;
  string src=c.Generate(doc,out note,true);
  var inputs=new StringBuilder(src);
  foreach(var file in Directory.GetFiles(Engine+@"\shaders","*.glsl").OrderBy(x=>x)
    .Concat(new[]{Engine+@"\tools\shaders.ps1",Engine+@"\tools\studio\MaterialCompiler.ps1",Compiler.Shaderc(),c.Source("f.spv")})){
    inputs.Append('\0').Append(Checksum(File.ReadAllBytes(file)));
  }
  string key;
  using(var sha=System.Security.Cryptography.SHA256.Create())key=BitConverter.ToString(sha.ComputeHash(Utf.GetBytes(inputs.ToString()))).Replace("-","");
  string cache=Project.Local(c.ProjectData.Work,key+".cache");
  if(File.Exists(cache)){
   var blob=File.ReadAllBytes(cache);
   if(blob.Length>=24){
    var spv=blob.Skip(4).ToArray();
    if(BitConverter.ToUInt32(blob,0)==Checksum(spv)){Console.WriteLine("Reusing "+c.Entry.Stage+" graph");return spv;}
   }
  }
  c.Compile(doc,-3,1,true);
  byte[] compiled=File.ReadAllBytes(c.Root+"/v1/surface.f.spv");
  AtomicWrite(cache,c.Root,BitConverter.GetBytes(Checksum(compiled)).Concat(compiled).ToArray());
  return compiled;
 }
 public static void Cook(Project p){
  string root=MaterialRoot(p);
  var bindings=Bindings(root);
  var catalog=Catalog(p);
  var archive=bindings.Slots.Count==0?null:new MaterialArchive(Project.Local(p.Assets,"assets.vk"));
  using(var stream=new MemoryStream())using(var w=new BinaryWriter(stream)){
   w.Write(bindings.Slots.Count);
   foreach(var pair in bindings.Slots.OrderBy(x=>x.Key,StringComparer.Ordinal)){
    int slot=int.Parse(pair.Key);
    var c=new Compiler(p,archive,catalog.Single(e=>e.Slot==slot));
    var doc=ResolveLook(root,pair.Value);
    var spv=CookFragment(c,doc);
    var record=archive.Record(slot);
    if(record.Skip(48).Take(16).Any(b=>b!=0))throw new InvalidDataException("Reserved parameter lane in use");
    var stage=Utf.GetBytes(c.Entry.Stage);
    w.Write(slot);w.Write(stage.Length);w.Write(stage);
    w.Write(Checksum(record)^Checksum(File.ReadAllBytes(c.Source("v.spv")))^Checksum(File.ReadAllBytes(c.Source("f.spv"))));
    foreach(double v in doc.Color)w.Write((float)v);
    w.Write((float)doc.Scalar);
    for(int j=3;j<=14;j++){
     int id;w.Write(doc.Maps.TryGetValue(j.ToString(),out id)&&id!=archive.Slots[slot].Maps[j-3]?id:-1);
    }
    w.Write(spv.Length);w.Write(spv);
    Console.WriteLine("{0} -> {1} #{2}, {3} bytes",pair.Value,c.Entry.Stage,slot,spv.Length);
   }
   var payload=stream.ToArray();
   if(payload.Length>64000000)throw new InvalidDataException("Material pack too large");
   AtomicWrite(Project.Local(p.Work,"materials.bin"),p.Work,Utf.GetBytes("ARQM").Concat(BitConverter.GetBytes(1)).Concat(BitConverter.GetBytes(Checksum(payload))).Concat(payload).ToArray());
  }
 }
#if COOK
 static int Main(string[] args){
  try{System.Threading.Thread.CurrentThread.CurrentCulture=System.Globalization.CultureInfo.InvariantCulture;Cook(Project.Load(args[0],Engine));return 0;}
  catch(Exception e){Console.Error.WriteLine(e);return 1;}
 }
#endif
}
