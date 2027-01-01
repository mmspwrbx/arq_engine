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
 TreeView resources;TextBox resourceFilter;
 readonly HashSet<string> expanded=new HashSet<string>{"res://","res://scenes","res://locations","res://src"};
 FrameworkElement ResourceTree(){
  var dock=new DockPanel();var bar=new DockPanel{Margin=new Thickness(0,0,0,4)};
  resourceFilter=Box("");resourceFilter.ToolTip="Filter resources";resourceFilter.TextChanged+=(s,e)=>RefreshAssets();
  Docked(bar,Block(Icon("Search"),panel,5),Dock.Left);Docked(bar,ActionIcon("Reload","","Rescan project",RefreshAssets),Dock.Right);
  bar.Children.Add(resourceFilter);Docked(dock,bar);
  resources=new TreeView{Background=Color(well),Foreground=Color(ink),BorderThickness=Gap(0),Padding=Gap(4)};
  dock.Children.Add(resources);return dock;
 }
 void RefreshAssets(){
  if(resources==null||scenePath==null)return;
  var dirs=new Dictionary<string,ItemsControl>{{"",resources}};
  string filter=resourceFilter.Text;
  resources.Items.Clear();
  Action<string,string,string,Action> add=(path,icon,tip,action)=>{
   if(path.IndexOf(filter,StringComparison.OrdinalIgnoreCase)<0)return;
   string parent="";
   foreach(string part in new[]{"res://"}.Concat(path.Split('/'))){
    string key=parent+part;bool leaf=key=="res://"+path;
    if(!dirs.ContainsKey(key)){
     var item=new TreeViewItem{Header=LabelIcon(leaf?icon:"Folder",part),Foreground=Color(ink),Padding=Gap(3),IsExpanded=!leaf&&(filter!=""||expanded.Contains(key))};
     if(leaf){
      item.ToolTip=tip;item.MouseDoubleClick+=(s,e)=>{action();e.Handled=true;};
      item.KeyDown+=(s,e)=>{if(e.Key==Key.Enter){action();e.Handled=true;}};
      item.ContextMenu=Menu();MenuItem(item.ContextMenu,"Open",action);MenuItem(item.ContextMenu,"Resource path",()=>Notify(tip));
     }else{
      string id=key;item.Expanded+=(s,e)=>{if(e.OriginalSource==item)expanded.Add(id);};item.Collapsed+=(s,e)=>{if(e.OriginalSource==item)expanded.Remove(id);};
     }
     dirs[parent].Items.Add(item);dirs[key]=item;
    }
    parent=key;if(!leaf&&key!="res://"){parent+="/";dirs[parent]=dirs[key];}
   }
  };
  string folder=sample?Kit:Path.GetDirectoryName(project.Scene);
  foreach(var file in (sample?Directory.GetFiles(folder):Files(folder)).Where(f=>f.EndsWith(".prefab")||f.EndsWith(".arq"))){
   bool prefab=file.EndsWith(".prefab");
   add("scenes/"+Project.Relative(folder,file),"PackedScene",file,()=>{if(prefab)Cmd("instance\t"+file);else ActivateScene(file,false);});
  }
  if(!sample){
   foreach(var file in Files(LocationFolder).Where(IsLocation))add("locations/"+Path.GetFileName(file),"WorldEnvironment","Location Prefab   /   "+file,()=>ActivateScene(file,false));
   foreach(var file in Files(project.Source).Where(Editable))add("src/"+Project.Relative(project.Source,file),"Script",file,()=>Go(file,1,1));
   foreach(var file in Files(project.Assets).Where(f=>Regex.IsMatch(f,@"\.(png|jpe?g|rgba|wav|ogg|mp3|webp|dds|ktx2|glb|gltf|mesh|anim|json|toml|glsl)$",RegexOptions.IgnoreCase))){
    add("assets/"+Project.Relative(project.Assets,file),"File",file,()=>{if(Editable(file))Go(file,1,1);else MessageBox.Show(Project.Relative(project.Root,file)+"\n"+new FileInfo(file).Length+" bytes   ·   read only","Resource");});
   }
   foreach(string mat in materials.Distinct().Where(x=>x.Length>0))add("materials/"+mat,"Object",mat,()=>Notify("Packed material    /    "+mat+"   ·   read only"));
  }
  for(int j=0;j<meshNames.Length;j++){int n=j;add("editor/"+meshNames[j],"MeshInstance3D","Place editor mesh",()=>SpawnProp(n));}
 }
}
