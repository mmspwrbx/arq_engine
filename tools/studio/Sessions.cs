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
partial class Studio{
 sealed class Page {
  public string File,Last="",Packet;
  public Process Host;
  public string[] Rules;public string SavedRules,PendingRules;
  public bool Dirty,Sync;
 }
 readonly List<Page> scenes=new List<Page>();
 StackPanel tabs;
 string tabsKey;
 void PickScene(bool create){
  if(playing||sample)return;
  Microsoft.Win32.FileDialog dlg=create?(Microsoft.Win32.FileDialog)new Microsoft.Win32.SaveFileDialog():new Microsoft.Win32.OpenFileDialog();
  dlg.Filter="ARQ Scene|*.arq";dlg.InitialDirectory=Path.GetDirectoryName(scenePath);
  if(dlg.ShowDialog()!=true)return;
  string path=Project.Local(Path.GetDirectoryName(project.Scene),dlg.FileName);
  if(create&&File.Exists(path)){Notify("Choose a new file name.");return;}
  ActivateScene(path,create);
 }
 void ActivateScene(string file,bool create){
  if(playing)return;
  var page=scenes.FirstOrDefault(x=>String.Equals(x.File,file,StringComparison.OrdinalIgnoreCase));
  if(page!=null&&page.Host==doc){Workspace(0);return;}
  ResetPlacement();StopPreview();lastGeneration=current=saved="";selected="0";waiting=false;header=null;
  scenePath=file;location=null;
  if(page==null){
   page=new Page{File=file};
   if(IsLocation(file)){
    location=page;page.Rules=ReadRules(file,create);page.SavedRules=String.Join(" ",page.Rules);
   }
   scenes.Add(page);
   page.Host=Spawn(Setup(Host,"--document",StateDir,StateDir),msg=>{
    if(!scenes.Contains(page))return;
    if(msg=="saved"){page.Sync=true;if(page.PendingRules!=null){page.SavedRules=page.PendingRules;page.PendingRules=null;if(page.Host==doc)Notify("Saved   /   "+Path.GetFileName(file));}return;}
    if(msg=="assets"){RefreshAssets();return;}
    if(!msg.StartsWith("state\t")){page.PendingRules=null;Notify(msg);return;}
    page.Packet=msg;
    string data=msg.Split(new[]{'\t'},3)[2];
    if(page.Sync){page.Last=data;page.Sync=false;RefreshAssets();}
    if(!playing||page.Host!=doc)page.Dirty=data!=page.Last||ChangedRules(page);
    if(page.Host==doc){saved=page.Last;State(msg);}
   });
   doc=page.Host;
   Cmd(create?"new":location!=null?"open_location\t"+file:sample&&!File.Exists(file)?"sample":"open\t"+file);
   if(create){if(location!=null)SaveLocation(page);else Cmd("save\t"+file);}
  }else{
   if(page.Rules!=null)location=page;
   doc=page.Host;saved=page.Last;
   if(page.Packet!=null)State(page.Packet);
  }
  DrawTabs();UpdateRun();Workspace(0);
 }
 void CloseScene(Page page){
  if(playing||page.Dirty&&MessageBox.Show("Discard changes in "+Path.GetFileName(page.File)+"?","ARQ Editor",MessageBoxButton.OKCancel)!=MessageBoxResult.OK)return;
  if(scenes.Count==1){Manager();return;}
  scenes.Remove(page);End(page.Host);
  if(doc==page.Host)ActivateScene(scenes.Last().File,false);else DrawTabs();
 }
 void DrawTabs(){
  string key=scenePath+"|"+String.Join("|",scenes.Select(p=>p.File+p.Dirty));
  if(tabsKey==key)return;tabsKey=key;tabs.Children.Clear();
  foreach(var p in scenes){
   var tab=ActionIcon(p.Rules!=null?"WorldEnvironment":"PackedScene",Path.GetFileNameWithoutExtension(p.File)+(p.Dirty?" (*)":""),p.File,()=>ActivateScene(p.File,false));
   var close=ActionIcon("Close","","Close scene",()=>CloseScene(p));
   tab.Background=close.Background=Color(p.Host==doc?panel:bg);
   tabs.Children.Add(Row(tab,close));
  }
  if(!sample)tabs.Children.Add(ActionIcon("Add","","New scene    Ctrl+N",()=>PickScene(true)));
 }
}
