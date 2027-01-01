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

partial class Studio : Window {
 static readonly string Recents=StateDir+@"\recent.txt";
 static readonly string Host=Kit+@"\ARQ.Host.exe";
 static bool Alive(Process p){return p!=null&&!p.HasExited;}
 static void End(Process p){
  if(!Alive(p))return;
  try{Process.Start(new ProcessStartInfo("taskkill.exe","/T /F /PID "+p.Id){UseShellExecute=false,CreateNoWindow=true}).WaitForExit(2500);}catch{if(Alive(p))p.Kill();}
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
  scenePath=sample?StateDir+@"\Alpine.arq":p.Scene;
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
 void ShutdownProject(){CloseMaterial();library=null;libraryPath=null;ResetPlacement();location=null;epoch++;SaveLayout();doc=null;Stop();StopPreview();foreach(var page in scenes)End(page.Host);scenes.Clear();layout=null;CloseCode();project=null;}
 void StopPreview(){var old=preview;preview=null;if(Alive(old)){Send(old,"quit");Task.Run(()=>{if(!old.WaitForExit(3000))End(old);});}}
 bool Leave(){
  if(bench!=null&&!bench.CanDiscard())return false;
  if(!CheckTabs())return false;
  return !scenes.Any(x=>x.Dirty)||MessageBox.Show("Discard unsaved scene changes?","ARQ Editor",MessageBoxButton.OKCancel)==MessageBoxResult.OK;
 }
}
