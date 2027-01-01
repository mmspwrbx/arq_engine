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


partial class Studio {
 static string MaterialRoot(Project project){
  return Project.Local(project.Root,Path.Combine(Path.GetDirectoryName(Path.GetDirectoryName(project.Scene)),"materials"));
 }
 static SurfaceEntry[] Catalog(Project project){
  string path=Project.Local(MaterialRoot(project),"catalog.json");
  if(!File.Exists(path))return new SurfaceEntry[0];
  return new JavaScriptSerializer().Deserialize<SurfaceEntry[]>(File.ReadAllText(path,Utf));
 }
 class Compiler {
  public Project ProjectData;
  public MaterialArchive Archive;
  public SurfaceEntry Entry;
  public string Fragment,Vertex,Root;
  public readonly Dictionary<int,string> Tex=new Dictionary<int,string>();
  public readonly Dictionary<int,string> AllMaps=new Dictionary<int,string>();
  public string Source(string ext){return Project.Local(ProjectData.Assets,"spv/"+Entry.Stage+"."+ext);}
  public Compiler(Project project,MaterialArchive archive,SurfaceEntry entry){
   if(entry.Source!="ARQ"||entry.Pipeline!="assets.vk/1257"||archive.Stage(entry.Slot)!=entry.Stage)throw new InvalidDataException("Profile does not match the archive pipeline");
   ProjectData=project;Archive=archive;Entry=entry;
   Root=Path.Combine(project.Work,"studio-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(Root);
   if(!Regex.IsMatch(entry.Stage,@"^[a-zA-Z0-9_]+$")||!Regex.IsMatch(entry.Pose,@"^-?[\d.]+(,-?[\d.]+){4}$"))throw new InvalidDataException("Invalid shader profile");
   Fragment=File.ReadAllText(Source("f.glsl"),Utf);
   Vertex=File.ReadAllText(Source("v.glsl"),Utf);
   var s=archive.Slots[entry.Slot];
   foreach(Match m in Regex.Matches(Fragment,@"layout\(binding=(\d+)\)\s*uniform\s+sampler2D(Array)?\s+(\w+);")){
    int j=int.Parse(m.Groups[1].Value);if(j<3||j>14)continue;
    int id=s.Maps[j-3];AllMaps[j]=m.Groups[3].Value;
    if(id<archive.Images.Count&&archive.Images[id].Layers==1&&!m.Groups[2].Success&&s.Samplers[j-3]<8&&!(entry.Locked??new int[0]).Contains(j))Tex[j]=AllMaps[j];
   }
  }
  public Look Default(){
   var doc=new Look{Slot=Entry.Slot,Scalar=Entry.Default,Color=Entry.RGB.Split(',').Select(s=>double.Parse(s,CultureInfo.InvariantCulture)).ToArray()};
   foreach(int j in Tex.Keys)doc.Maps[j.ToString()]=Archive.Slots[doc.Slot].Maps[j-3];
   Wires.Add(doc,"Material Output",365,130).Pins[0]=Wires.Add(doc,"Surface",55,130).Id;
   return doc;
  }
  public void Validate(Look doc){
   if(doc==null||doc.Format!=1||doc.Slot!=Entry.Slot||doc.Color==null||doc.Color.Length!=3||doc.Color.Any(x=>!(x>=0&&x<=1))||
     !(doc.Scalar>=0&&doc.Scalar<=2&&doc.Sun>=0&&doc.Sun<=2&&doc.Haze>=0&&doc.Haze<=1&&doc.Background>=0&&doc.Background<=1)||
     doc.Draft==null||doc.Draft.Length>500000||doc.Maps==null||doc.Maps.Count!=Tex.Count)throw new InvalidDataException("Incompatible material variant");
   foreach(int j in Tex.Keys){
    int id;
    if(!doc.Maps.TryGetValue(j.ToString(),out id)||id<0||id>=Archive.Images.Count||Archive.Images[id].Layers!=1||Archive.Images[id].Format!=5)throw new InvalidDataException("Incompatible image");
   }
   Wires.Check(doc);
  }
  // Restrict custom fragments to the original interface and preprocessor contract.
  static string Interface(string code){
   var s=Regex.Replace(code,@"/\*[\s\S]*?\*/|//[^\n]*","");
   return String.Join("\n",Regex.Matches(s,@"(?m)^\s*#[^\n]+|\blayout\s*\([^)]+\)\s*(?:uniform\s+\w+\s*\{[^}]*\}[^;]*|[^;]+);|\b(?:uniform|buffer|shared|attribute|varying|push_constant|gl_FragDepth|gl_SampleMask|gl_FragStencilRefARB)\b").Cast<Match>().Select(m=>m.Value.Trim()));
  }
  public string Generate(Look doc,out string note,bool cook=false){
   Validate(doc);
   string code=doc.Draft==""?Fragment:doc.Draft;
   if(Interface(code)!=Interface(Fragment))throw new InvalidDataException("Shader interface or directives changed. Keep the original stages and bindings.");
   if(cook&&(doc.Draft!=""||!Regex.IsMatch(code,@"uniform Material\{vec4 year_state;\s*vec4 _gapyear_state;")||Regex.Matches(code,@"\b_gapyear_state\b").Count!=1))throw new InvalidDataException("Game assignments require the original fragment and reserved parameter vector. Use the graph to edit RGB.");
   if(cook||!doc.Color.SequenceEqual(Default().Color)){
    string source="vec3("+Entry.RGB+")";
    if(Regex.Matches(code,Regex.Escape(source)).Count!=1)throw new InvalidDataException("Color anchor missing or ambiguous. Reset color before editing that literal.");
    code=code.Replace(source,cook?"_gapyear_state.rgb":Wires.Vec(doc.Color));
   }
   if(cook||doc.Scalar!=Entry.Default){
    if(Regex.Matches(code,Regex.Escape(Entry.Anchor)).Count!=1)throw new InvalidDataException("Numeric anchor missing or ambiguous");
    code=code.Replace(Entry.Anchor,(cook?"_gapyear_state.a":Wires.Num(doc.Scalar))+Regex.Replace(Entry.Anchor,@"^[0-9.]+",""));
   }
   var graph=Wires.Emit(doc,Tex,out note);
   int end=code.LastIndexOf('}');
   if(end<0||end<code.LastIndexOf("void main",StringComparison.Ordinal))throw new InvalidDataException("Expected fragment main");
   return code.Insert(end,"\n// ARQ material output\n"+graph+"\n");
  }
  // Feed the real fragment stage with controlled samples for procedural varyings.
  public string Swatch(){
   var src=new StringBuilder(@"#version 450
layout(binding=0) uniform Cam{mat4 vw;mat4 proj;mat4 ls[4];vec4 eye;vec4 screen;vec4 env[26];};
layout(location=0)in vec3 position;
layout(location=1)in vec3 normal;
layout(location=2)in vec4 color;
layout(location=3)in vec2 uv;
layout(location=6)in mat4 spin;
");
   var main=new StringBuilder(@"void main(){
vec3 q=mat3(spin)*position;
vec3 normalVS=normalize(mat3(spin)*normal);
vec3 normalWS=transpose(mat3(vw))*normalVS;
vec3 anchor=eye.xyz+transpose(mat3(vw))*vec3(0,0,-4);
vec3 point=anchor+transpose(mat3(vw))*q;
gl_Position=vec4(q.x*0.455,-q.y*0.81,0.5-0.31*q.z,1.);
");
   var defaults=new Dictionary<string,string>{{"world","point"},{"wpos","point"},{"p","point"},{"baseOrigin","anchor"},{"vnormal","normalVS"},{"n","normalWS"},{"UV","uv"},{"UV2","vec2(2.,0.)"},{"COLOR","color"},{"lit","vec3(.8)"},{"shade","vec3(.25)"},{"height","q.y+1."},{"vegetation","1."},{"biome","vec3(.32,.68,.64)"},{"page","vec3(0.)"},{"tint","vec3(.42,.54,.15)"},{"macroSoil","vec4(.35,.52,.45,.5)"},{"macroNormal","vec4(0.,1.,0.,0.)"}};
   foreach(Match m in Regex.Matches(Fragment,@"layout\(location=(\d+)\)\s*in\s+(\w+)\s+(\w+);")){
    string type=m.Groups[2].Value,name=m.Groups[3].Value;
    string semantic=Regex.Match(Fragment,@"(\w+)="+name+";").Groups[1].Value;
    if(semantic=="")semantic=name;
    src.AppendLine("layout(location="+m.Groups[1].Value+")out "+type+" "+name+";");
    string value;
    if(!defaults.TryGetValue(semantic,out value))value=type+"(0.)";
    main.AppendLine(name+"="+value+";");
   }
   return src.ToString()+main+"}\n";
  }
  public static string Shaderc(){
   string input=Environment.GetEnvironmentVariable("ARQ_SHADERC");
   if(!String.IsNullOrEmpty(input)&&File.Exists(input))return input;
   string root=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),"Blender Foundation");
   if(Directory.Exists(root))foreach(string dir in Directory.GetDirectories(root).OrderByDescending(x=>x)){
    var f=Path.Combine(dir,"blender.shared","shaderc_shared.dll");if(File.Exists(f))return f;
   }
   var steam=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),@"Steam\steamapps\common\Blender\blender.shared\shaderc_shared.dll");
   if(File.Exists(steam))return steam;
   throw new IOException("Set ARQ_SHADERC to shaderc_shared.dll");
  }
  public string Compile(Look doc,int shape,int rev,bool cook=false){
   string note;string frag=Generate(doc,out note,cook);
   string dir=Path.Combine(Root,"v"+rev);
   Directory.CreateDirectory(dir);
   var rows=frag.Split('\n');
   for(int i=0;i<rows.Length;i++)if(rows[i].TrimStart().StartsWith("#include"))rows[i]+="\n#line "+(i+2);
   File.WriteAllText(dir+"/surface.f.glsl",String.Join("\n",rows),Utf);
   if(shape==-3)File.Copy(Source("v.spv"),dir+"/surface.v.spv",true);
   else File.WriteAllText(dir+"/surface.v.glsl",Swatch(),Utf);
   var slot=Archive.Slots[doc.Slot];
   File.WriteAllLines(dir+"/maps.txt",Tex.Keys.Select(j=>j+" "+doc.Maps[j.ToString()]+" "+slot.Samplers[j-3]),Utf);
   File.WriteAllBytes(dir+"/mesh.bin",Archive.Geometry(shape));
   string script=Path.Combine(Engine,@"tools\studio\MaterialCompiler.ps1");
   var info=Setup("powershell.exe","-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "+Q(script)+" -Library "+Q(Shaderc())+(shape==-3?"":" -Swatch"),dir,Root);
   using(var p=Process.Start(info)){
    var output=p.StandardOutput.ReadToEndAsync();var errors=p.StandardError.ReadToEndAsync();
    p.WaitForExit();if(p.ExitCode!=0)throw new InvalidDataException((errors.Result+output.Result).Trim());
   }
   SpirvInterface.Check(Source("f.spv"),dir+"/surface.f.spv");
   return note;
  }
 }
}
