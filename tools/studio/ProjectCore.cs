using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Collections.Generic;
using System.Diagnostics;
using System.Text.RegularExpressions;

sealed class Project {
 public bool Stage;
 public string Root,Name,Entry,Preview,Assets,Scene,Source,Config,Engine;
 public static readonly Encoding Utf=new UTF8Encoding(false,true);
 public static string Local(string root,string path) {
  string full=Path.GetFullPath(Path.Combine(root,path));
  if(!full.StartsWith(root.TrimEnd('\\')+"\\",StringComparison.OrdinalIgnoreCase))throw new IOException("Path escapes project");
  for(string check=full;check.Length>root.Length;check=Path.GetDirectoryName(check))
   if((File.Exists(check)||Directory.Exists(check))&&(File.GetAttributes(check)&FileAttributes.ReparsePoint)!=0)throw new IOException("Linked project paths are not supported");
  return full;
 }
 public static string Relative(string root,string full){
  return Uri.UnescapeDataString(new Uri(root.TrimEnd('\\')+"\\").MakeRelativeUri(new Uri(full)).ToString());
 }
 public static Project Load(string root,string engine) {
  root=Path.GetFullPath(root).TrimEnd('\\');
  if(!Path.GetPathRoot(root).Equals("C:\\",StringComparison.OrdinalIgnoreCase))throw new IOException("Use a local project on C");
  var info=new Dictionary<string,string>();
  foreach(string line in File.ReadAllLines(Local(root,"project.arq.toml"),Utf)){
   if(line.Trim().Length==0||line.TrimStart().StartsWith("#"))continue;
   var m=Regex.Match(line,"^\\s*(\\w+)\\s*=\\s*(?:\"([^\"]*)\"|(\\d+))\\s*$");
   if(!m.Success)throw new IOException("Invalid project setting "+line);
   info.Add(m.Groups[1].Value,m.Groups[2].Value+m.Groups[3].Value);
  }
  var p=new Project{Stage=info.ContainsKey("stage")&&info["stage"]=="1",Root=root,Name=info["name"],Entry=info["entry"],Preview=info.ContainsKey("preview")?info["preview"]:"",
   Source=Local(root,info["sources"]),Scene=Local(root,info["scene"]),Assets=Local(root,info["assets"]),Config=Local(root,info["config"]),
   Engine=Path.GetFullPath(Path.Combine(root,info["engine"]))};
  if(info["format"]!="1"||info["api"]!="0.1"||!String.Equals(p.Engine,engine,StringComparison.OrdinalIgnoreCase)
    ||!Regex.IsMatch(p.Entry,"^[a-zA-Z0-9_-]+$")||!Regex.IsMatch(p.Preview,"^[a-zA-Z0-9_-]*$"))throw new IOException("Expected ARQ project format 1 / API 0.1 with the current engine");
  string manifest=File.ReadAllText(Local(root,"Cargo.toml"));
  var dep=Regex.Match(manifest,"(?m)^arq-engine\\s*=\\s*\\{[^}]*path\\s*=\\s*\"([^\"]+)\"");
  if(!dep.Success||!String.Equals(Path.GetFullPath(Path.Combine(root,dep.Groups[1].Value)),engine,StringComparison.OrdinalIgnoreCase)
   ||!File.Exists(Path.Combine(p.Source,"main.rs"))||!File.Exists(p.Config)||!Directory.Exists(p.Assets))throw new IOException("Check Cargo dependency, sources, config and assets");
  return p;
 }
 public static Project Create(string root,string engine){
  root=Path.GetFullPath(root);
  if(!root.StartsWith(@"C:\",StringComparison.OrdinalIgnoreCase)||root.Contains("'")||root.Contains("#")||Directory.Exists(root)&&Directory.EnumerateFileSystemEntries(root).Any())throw new IOException("Use a new empty directory on C");
  var name=Path.GetFileName(root);if(name.Length==0)throw new IOException("Enter a project name");
  var rel=Relative(root,engine);
  foreach(var dir in new[]{"src","scenes","assets",".cargo"})Directory.CreateDirectory(Path.Combine(root,dir));
  Action<string,string> write=(file,data)=>File.WriteAllText(Path.Combine(root,file),data.Replace("{engine}",rel),Utf);
  write("project.arq.toml","format = 1\nname = \""+name+"\"\nengine = \"{engine}\"\napi = \"0.1\"\nsources = \"src\"\nassets = \"assets\"\nscene = \"scenes/Main.arq\"\nconfig = \".cargo/config.toml\"\nentry = \"arq-starter\"\n");
  write("Cargo.toml","[package]\nname = \"arq-starter\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\narq-engine = { path = \"{engine}\" }\n");
  write(".cargo/config.toml","[source.crates-io]\nreplace-with = \"arq-vendor\"\n[source.arq-vendor]\ndirectory = \"{engine}/vendor/ecs\"\n");
  write("Cargo.lock",File.ReadAllText(Path.Combine(engine,"Cargo.lock"))+"\n[[package]]\nname = \"arq-starter\"\nversion = \"0.1.0\"\ndependencies = [\"arq-engine\"]\n");
  write("src/main.rs","use arq_engine::ecs::{Execution, Simulation};\n\nfn main() {\n    let mut scene = Simulation::new(Execution::Serial);\n    scene.run();\n    println!(\"ARQ ready on {:?}\", arq_engine::adapter());\n}\n");
  write("scenes/Main.arq","ARQ-SCENE\t2\t1070\t100\t1\t0 100 3650 0 120 104 0\n");
  write(".gitignore","/target/\n");return Load(root,engine);
 }
 public string Binary(string name){return Local(Root,@"target\release\"+name+".exe");}
 public string Work {get{string dir=Local(Root,@"target\editor");Directory.CreateDirectory(dir);return dir;}}
}

partial class Studio {
 static string Kit {get{return AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\');}}
 static string Engine {get{return Path.GetFullPath(Path.Combine(Kit,Path.GetFileName(Kit).Equals("dist",StringComparison.OrdinalIgnoreCase)?"..":@"..\.."));}}
 static string StateDir {get{
  string path=Project.Local(Engine,Environment.GetCommandLineArgs().Contains("--verify-project")?@"target\dev-integration\editor":@"target\editor");Directory.CreateDirectory(path);return path;
 }}
 static readonly Encoding Utf=Project.Utf;
 static string Q(string value){return "\""+value+"\"";}
 static ProcessStartInfo Setup(string exe,string args,string cwd,string work){
  var si=new ProcessStartInfo(exe,args){UseShellExecute=false,CreateNoWindow=true,RedirectStandardInput=true,RedirectStandardOutput=true,RedirectStandardError=true,WorkingDirectory=cwd,StandardOutputEncoding=Utf,StandardErrorEncoding=Utf};
  var profile=work+@"\profile";Directory.CreateDirectory(profile);
  si.EnvironmentVariables["LOCALAPPDATA"]=profile;
  si.EnvironmentVariables["APPDATA"]=profile;
  si.EnvironmentVariables["TEMP"]=si.EnvironmentVariables["TMP"]=work;
  si.EnvironmentVariables["CARGO_NET_OFFLINE"]="true";
  return si;
 }
}
