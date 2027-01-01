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
using System.Windows.Threading;
using System.Text.RegularExpressions;
using System.Globalization;
using System.Runtime.InteropServices;
using Forms = System.Windows.Forms;
using Avalon = ICSharpCode.AvalonEdit;
using Dict = System.Collections.Generic.Dictionary<string, object>;

sealed class Project {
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
  var p=new Project{Root=root,Name=info["name"],Entry=info["entry"],Preview=info.ContainsKey("preview")?info["preview"]:"",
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
 public string Work {get{string dir=Local(Root,@"target\location-authoring");Directory.CreateDirectory(dir);return dir;}}
}

partial class Studio : Window {
 static readonly string Kit=AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\');
 static readonly string Engine=Path.GetFullPath(Kit+@"\..\..");
 static readonly string Recents=Kit+@"\recent.txt";
 static readonly string Host=Kit+@"\ARQ.Host.exe";
 static readonly Encoding Utf=Project.Utf;
 static string Q(string value){return "\""+value+"\"";}
 static bool Alive(Process p){return p!=null&&!p.HasExited;}
 static void End(Process p){
  if(!Alive(p))return;
  try{Process.Start(new ProcessStartInfo("taskkill.exe","/T /F /PID "+p.Id){UseShellExecute=false,CreateNoWindow=true}).WaitForExit(2500);}catch{if(Alive(p))p.Kill();}
 }
 static ProcessStartInfo Setup(string exe,string args,string cwd,string work){
  var si=new ProcessStartInfo(exe,args){UseShellExecute=false,CreateNoWindow=true,RedirectStandardInput=true,RedirectStandardOutput=true,RedirectStandardError=true,WorkingDirectory=cwd,StandardOutputEncoding=Utf,StandardErrorEncoding=Utf};
  var profile=work+@"\profile";Directory.CreateDirectory(profile);
  si.EnvironmentVariables["LOCALAPPDATA"]=profile;
  si.EnvironmentVariables["APPDATA"]=profile;
  si.EnvironmentVariables["TEMP"]=si.EnvironmentVariables["TMP"]=work;
  si.EnvironmentVariables["CARGO_NET_OFFLINE"]="true";
  return si;
 }
 void Post(Action f){if(!Dispatcher.HasShutdownStarted)Dispatcher.BeginInvoke(f);}
 Process Spawn(ProcessStartInfo si,Action<string> receive){
  var p=new Process{StartInfo=si};
  DataReceivedEventHandler output=(sender,e)=>{if(e.Data!=null)Post(()=>receive(e.Data));};
  p.OutputDataReceived+=output;p.ErrorDataReceived+=output;p.Start();p.BeginOutputReadLine();p.BeginErrorReadLine();return p;
 }
 static void Send(Process p,string line){
  if(!Alive(p))return;
  try{var data=Utf.GetBytes(line+"\n");p.StandardInput.BaseStream.Write(data,0,data.Length);p.StandardInput.BaseStream.Flush();}catch(IOException){}
 }
 Project project,provider;
 Process doc,preview,job,game;
 string current="",saved="",scenePath,site="forest",lastGeneration="",worldFile;
 bool playing,sample,waiting,grid=true;int tool,epoch;
 string[] header;string[][] objects=new string[0][];string selected="0";
 void Cmd(string command){if(placement){Notify("Return to Local before editing.");return;}if(Alive(doc))Send(doc,command);}
 void Notify(string msg){status.Text=msg;Log(msg);}
 void State(string msg){
  if(!msg.StartsWith("state\t")){Notify(msg);return;}
  string[] packet=msg.Split(new[]{'\t'},3);selected=packet[1];
  string before=current;current=packet[2];
  var rows=current.TrimEnd('\x1e').Split('\x1e');header=rows[0].Split('\t');objects=rows.Skip(1).Select(a=>a.Split('\t')).ToArray();
  if(waiting){saved=current;waiting=false;}
  var cfg=header[5].Split(' ');bool world=cfg[0]=="1";
  var generation=world?String.Join("/",header[2],header[3],cfg[1],cfg[2],cfg[3],site):cfg[0];
  views.Visibility=world?Visibility.Visible:Visibility.Collapsed;
  if(generation!=lastGeneration){lastGeneration=generation;grid=!world;StartPreview(world);}
  else if(preview!=null)Send(preview,msg);
  gridButton.Background=Color(grid?hot:panel);
  if(!playing||before.Length==0)RefreshDetails();
  UpdateTitle();
 }
 void Open(Project p,bool alpine){
  if(!Leave())return;
  ShutdownProject();epoch++;header=null;objects=new string[0][];project=p;sample=alpine;site="forest";current=saved=lastGeneration="";selected="0";waiting=true;
  scenePath=sample?Kit+@"\Alpine.arq":p.Scene;
  worldFile=sample?null:p.Root+@"\world.provider";
  provider=!sample&&p.Preview!=""?p:null;
  if(provider==null&&worldFile!=null&&File.Exists(worldFile))provider=Project.Load(Path.Combine(p.Root,File.ReadAllText(worldFile).Trim()),Engine);
  BuildShell();ActivateScene(scenePath,false);
  if(!sample){
   var recent=new[]{p.Root}.Concat(Recent()).Distinct(StringComparer.OrdinalIgnoreCase).Take(12).ToArray();
   File.WriteAllLines(Recents,recent,Utf);
  }
 }
 IEnumerable<string> Recent(){return File.Exists(Recents)?File.ReadAllLines(Recents).Where(Directory.Exists):new string[0];}
 void SaveScene(){
  if(playing||current=="")return;
  if(location!=null){SaveLocation(location);return;}
  Cmd("save\t"+scenePath);Notify("Save requested   /   "+Path.GetFileName(scenePath));
 }
 void ShutdownProject(){ResetPlacement();location=null;epoch++;SaveLayout();doc=null;Stop();StopPreview();foreach(var page in scenes)End(page.Host);scenes.Clear();layout=null;CloseCode();project=null;}
 void StopPreview(){var old=preview;preview=null;if(Alive(old)){Send(old,"quit");Task.Run(()=>{if(!old.WaitForExit(3000))End(old);});}}
 bool Leave(){
  if(!CheckTabs())return false;
  return !scenes.Any(x=>x.Dirty)||MessageBox.Show("Discard unsaved scene changes?","ARQ Editor",MessageBoxButton.OKCancel)==MessageBoxResult.OK;
 }
}
