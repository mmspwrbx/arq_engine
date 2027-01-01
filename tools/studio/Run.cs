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

partial class Studio {
 string[] materials=new string[0];bool compiled;int revision;
 TextBlock camera,load;
 void Log(string text){
  if(verifying)TraceVerification(text);
  if(console==null)return;
  var m=Regex.Match(text,@"-->\s+(.+):(\d+):(\d+)");
  bool error=Regex.IsMatch(text,@"\berror(?:\[|\s|:)",RegexOptions.IgnoreCase);
  bool warning=Regex.IsMatch(text,@"^\s*warning(?:\[|:)");
  var b=Text(text,error?severityColors[1]:warning?severityColors[2]:muted,12);
  b.FontFamily=new FontFamily("Consolas");b.Margin=new Thickness(9,1,6,1);
  if(m.Success&&project!=null){
   string file=Path.GetFullPath(Path.Combine(project.Root,m.Groups[1].Value));
   if(ProjectFile(file)&&Editable(file)){
    b.Cursor=Cursors.Hand;int line=int.Parse(m.Groups[2].Value),column=int.Parse(m.Groups[3].Value);
    b.MouseLeftButtonUp+=(s,e)=>Go(file,line,column);
   }
  }
  if(error||warning)Problem(text,b);
  console.Items.Add(b);if(console.Items.Count>600)console.Items.RemoveAt(0);
  console.ScrollIntoView(b);
 }
 void StartPreview(bool world){
  if(activeWorkspace==3)return;
  StopPreview();primed=false;watch.Restart();metrics.Text="Waiting for world preview...";int rev=++revision;
  materials=new string[0];load.Text="Connecting viewport...";camera.Text="";
  if(world&&provider==null){load.Text="Choose a world provider in Project";return;}
  if(world&&!File.Exists(provider.Binary(provider.Preview))){
   Build("build",provider,true,()=>{if(rev==revision)StartPreview(true);});return;
  }
  string exe=world?provider.Binary(provider.Preview):Host;
  var start=Setup(exe,world?site:"",StateDir,StateDir);
  start.EnvironmentVariables["ARQ_STUDIO_PARENT"]=surface.Handle.ToInt64().ToString();
  start.EnvironmentVariables["ARQ_STUDIO_KIT"]=Kit+@"\content";
  if(placement){start.EnvironmentVariables["ARQ_LOCATION_SEED"]=placementSeed;start.EnvironmentVariables["ARQ_LOCATION_DRAFT"]=draft;start.EnvironmentVariables["ARQ_LOCATION_POSE"]=pose;}
  start.EnvironmentVariables["ARQ_STUDIO_WORLD"]=placement?SurveyHeader:current.Split('\x1e')[0];
  if(world)start.EnvironmentVariables["ARQ_STUDIO_ASSETS"]=provider.Assets;
  Process child=null;
  child=Spawn(start,msg=>{
   if(preview!=child)return;
   if(msg.StartsWith("@")){if(!placement)Cmd(msg.Substring(1));}
   else if(msg.StartsWith("#camera ")){SampleFrames();camera.Text="XYZ   "+msg.Substring(8).Replace(" ","   ");load.Text="";}
   else if(msg.StartsWith("#materials ")){materials=msg.Substring(11).Split('\t');RefreshAssets();}
   else if(msg.StartsWith("#child")){load.Text=world?"Streaming world...":"";}
   else if(msg.Length>0&&!msg.StartsWith("#sky "))Log(msg);
  });
  preview=child;
  if(placement)Send(preview,marker);
  if(location!=null&&!placement)Send(preview,"bounds\t"+location.Rules[7]);
  if(placement)Send(preview,"state\t0\t"+SurveyHeader+"\x1e");
  else Send(preview,"state\t"+selected+"\t"+current);
  Send(preview,"grid\t"+(grid?"1":"0"));Send(preview,"tool\t"+tool);
  Task.Run(()=>{child.WaitForExit();Post(()=>{if(preview==child){load.Text="Viewport stopped";Notify("Preview exited "+child.ExitCode+". See Console.");}});});
 }
 void Build(string action,Project target,bool adapter,Action then){
  if(Alive(job)||target==null){Notify("Finish or cancel the current build.");return;}
  buildMessages.Clear();RefreshProblems();
  if(!adapter)SwitchBottom(1);
  var args="-NoProfile -ExecutionPolicy Bypass -File "+Q(Engine+@"\tools\studio\build.ps1")+" -Root "+Q(target.Root)+" -Action "+action+" -Bin "+(adapter?target.Preview+" -Preview":target.Entry+(target.Stage&&action=="build"?" -Stage":""));
  var info=Setup("powershell.exe",args,target.Root,target.Work);
  // A GUI launched from pwsh can inherit a module path for another PowerShell version.
  info.EnvironmentVariables["PSModulePath"]=Path.Combine(Environment.SystemDirectory,@"WindowsPowerShell\v1.0\Modules");
  if(adapter)StopPreview();
  Notify(action+"   /   "+target.Name+(adapter?" preview":""));
  var p=Spawn(info,Log);job=p;UpdateRun();
  Task.Run(()=>{p.WaitForExit();Post(()=>{
   if(job!=p)return;
   job=null;UpdateRun();compiled=p.ExitCode==0;
   Notify(action+"   /   "+(compiled?"succeeded":"failed   ·   select a location in Console"));
   if(compiled&&then!=null)then();
  });});
 }
 void Run(){
  if(playing||Alive(job)||survey!=null)return;
  if(location!=null){if(placement)ReturnLocal();else Survey();return;}
  if(sample||project.Preview==""){playing=true;Cmd("play");UpdateRun();return;}
  if(!SaveAll())return;
  Build("build",project,false,()=>{
   var info=Setup(project.Stage?Project.Local(project.Root,@"target\candidate\"+project.Entry+".exe"):project.Binary(project.Entry),(verifying?"smoke game silent forest 1080 seed=":"seed=")+header[2],verifying?StateDir:project.Root,verifying?StateDir:project.Work);
   info.EnvironmentVariables["PATH"]=project.Assets+@"\amd;"+info.EnvironmentVariables["PATH"];
   StopPreview();var p=Spawn(info,Log);game=p;playing=true;UpdateRun();Notify("Playing   /   isolated profile");
   Task.Run(()=>{p.WaitForExit();Post(()=>{if(game==p){if(verifying)verifyExit=p.ExitCode;Stop();}});});
  });
 }
 void Stop(){
  if(placement&&doc!=null){ReturnLocal();return;}
  var build=job;job=null;End(build);UpdateRun();
  if(!playing)return;playing=false;UpdateRun();
  if(game!=null){var g=game;game=null;if(Alive(g)){g.CloseMainWindow();Task.Run(()=>{if(!g.WaitForExit(3500))End(g);});}
   if(doc!=null&&header!=null)StartPreview(header[5].StartsWith("1 "));
  }else Cmd("play");
  Notify("Stopped   /   edit state restored");
 }
 void Provider(){
  if(project==null||sample||project.Preview!="")return;
  var folder=Choose();if(folder==null)return;
  Link(Project.Load(folder,Engine));
 }
 void Link(Project p){
  if(p.Preview==""||!File.Exists(p.Assets+@"\assets.vk"))throw new IOException("Choose a project with an ARQ world adapter");
  provider=p;File.WriteAllText(worldFile,Project.Relative(project.Root,p.Root),Utf);
  Notify("World provider   /   "+p.Name);if(header[5].StartsWith("1 "))StartPreview(true);
 }
 void AddWorld(){
  if(location!=null){Notify("Location Prefabs use a local origin. Use Preview Placement to inspect the world.");return;}
  if(playing||sample)return;
  if(provider==null){MessageBox.Show("Select a trusted project with a compiled ARQ world adapter and its asset library. Assets stay in place.","World provider");Provider();}
  if(provider!=null){Cmd("world\t"+header[2]+"\t100\t1\t100\t3650\t0\t120\t104\t0");Workspace(0);}
 }
}
