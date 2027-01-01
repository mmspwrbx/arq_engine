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
 MaterialArchive library;
 string libraryPath;
 void AddMaterials(Action<string,string,string,Action> add){
  if(project==null||project.Preview=="")return;
  try{
   var catalog=Catalog(project);if(catalog.Length==0)return;
   string path=Project.Local(project.Assets,"assets.vk");
   if(path!=libraryPath){library=new MaterialArchive(path);libraryPath=path;}
   foreach(var e in catalog){
    var slot=library.Slots[e.Slot];
    add("materials/"+e.Title+"  ·  "+e.Slot,"Object",slot.Name+"   /   "+e.Stage,()=>OpenMaterial(e,null));
   }
   for(int i=0;i<library.Slots.Count;i++){
    int index=i;if(catalog.Any(e=>e.Slot==index))continue;
    var slot=library.Slots[i];
    add("materials/Packed/"+slot.Name+"  ·  "+index,"Object","Inspect packed data",()=>Packed(index));
   }
   foreach(var f in Directory.GetFiles(MaterialRoot(project)).Where(x=>x.EndsWith(".arqmat")||x.EndsWith(".arqlook"))){
    add("materials/"+(f.EndsWith(".arqlook")?"Presets/":"Variants/")+Path.GetFileName(f),"Object",f,()=>{
     try{var doc=ReadLook(f);OpenMaterial(catalog.Single(e=>e.Slot==doc.Slot),f);}catch(Exception err){Notify(err.Message);}
    });
   }
  }catch(Exception e){Notify("Material catalog   /   "+e.Message);}
 }
 static void SaveLook(string root,string file,string work,Look state,string expected){
  Project.Local(root,file);
  if(File.Exists(file)&&Look.Decode(File.ReadAllText(file,Utf)).Encode()!=expected)throw new IOException("File changed on disk. Save a new variant.");
  string tmp=Path.Combine(work,Guid.NewGuid()+".new");File.WriteAllText(tmp,state.Encode(),Utf);
  if(File.Exists(file))File.Replace(tmp,file,null);else File.Move(tmp,file);
 }
 Look ReadLook(string path){
  Project.Local(MaterialRoot(project),path);
  if(new FileInfo(path).Length>2097152)throw new IOException("Material too large");
  return Look.Decode(File.ReadAllText(path,Utf));
 }
 void Packed(int slot){
  var s=library.Slots[slot];var list=new StackPanel{Margin=Gap(14)};
  list.Children.Add(Text("Packed  /  "+s.Name+"    #"+slot+"    ·    read only",gold,17));
  list.Children.Add(Text("No authoring profile registered for this stage.",muted));
  for(int i=0;i<12;i++){
   int id=s.Maps[i];var r=Row(Text("Binding "+(i+3)+"    /    "+(id>=65530?"runtime":"image "+id)+"    "));
   if(id<library.Images.Count)r.Children.Add(new Image{Width=64,Height=54,Source=library.Thumbnail(id)});
   list.Children.Add(Block(r,well,4));
  }
  list.Children.Add(Text(library.Fields(slot,Path.Combine(project.Assets,"layouts.json")),muted,12));
  new Window{Owner=this,Title="Material   /   "+s.Name,Width=480,Height=630,Background=Color(well),Content=Scroll(list),WindowStartupLocation=WindowStartupLocation.CenterOwner}.ShowDialog();
 }
 void OpenMaterial(SurfaceEntry entry,string file){
  if(placement||playing||Alive(job)||survey!=null){Notify("Stop the current preview or build first.");return;}
  if(!File.Exists(project.Binary(project.Preview))){
   Build("build",project,true,()=>OpenMaterial(entry,file));return;
  }
  try{
   var engine=new Compiler(project,library,entry);
   var bench=new Bench(this,engine,file==null?engine.Default():ReadLook(file),file);
   StopPreview();bench.Show();
  }catch(Exception e){Notify("Material Studio   /   "+e.Message);}
  finally{
   if(header!=null&&preview==null)StartPreview(header[5].StartsWith("1 "));
   RefreshAssets();
  }
 }
 sealed partial class Bench {
  readonly Studio owner;
  readonly Compiler compiler;
  readonly MaterialSession session;
  readonly Window window;
  readonly StackPanel inspector=new StackPanel();
  readonly DockPanel root=new DockPanel(),workspace=new DockPanel();
  readonly Grid lowerPanel=new Grid();
  readonly Image image=new Image{Stretch=Stretch.Uniform,Cursor=Cursors.Hand};
  readonly TextBlock message=Text("",muted,13),statsA=Text("",muted,12),statsB=Text("",muted,12);
  readonly DispatcherTimer timer=new DispatcherTimer();
  readonly List<string> undo=new List<string>(),redo=new List<string>();
  readonly Look[] snapshots=new Look[2];
  readonly Avalon.TextEditor fragment,vertex,generated;
  readonly HashSet<string> folded=new HashSet<string>{"Packed block"};
  Look doc;
  string saved,path,lastGood,pendingSave;
  Action finishSave;
  int shape=-3,channel=1,selectedNode,serial,tab;
  double yaw=.35,pitch=.16;
  bool busy,again,closed,sync;
  Point? orbit;
  Button[] tabs;
  public Bench(Studio parent,Compiler engine,Look state,string file){
   compiler=engine;owner=parent;doc=state;engine.Validate(doc);path=file;saved=doc.Encode();
   snapshots[0]=engine.Default();snapshots[1]=doc.Copy();
   session=new MaterialSession(engine);
   window=new Window{Width=Math.Min(1510,SystemParameters.WorkArea.Width),Height=Math.Min(1010,SystemParameters.WorkArea.Height),MinWidth=1040,MinHeight=690,Background=Color(bg),Foreground=Color(ink),FontFamily=owner.FontFamily,WindowStartupLocation=WindowStartupLocation.CenterOwner,Content=root};
   if(owner.IsVisible)window.Owner=owner;
   window.Resources.MergedDictionaries.Add(parent.Resources);
   vertex=ShaderBox(true);fragment=ShaderBox(false);generated=ShaderBox(true);vertex.Text=engine.Vertex;
   fragment.TextChanged+=(s,e)=>{if(sync)return;string text=fragment.Text;Change(()=>doc.Draft=text==engine.Fragment?"":text,false,false);message.Text="Draft changed    ·    Ctrl+Enter to compile";};
   timer.Tick+=(s,e)=>{timer.Stop();Preview();};
   window.Closing+=(s,e)=>{if(saved!=doc.Encode()&&MessageBox.Show(window,"Discard unsaved material changes?","Material Studio",MessageBoxButton.OKCancel)!=MessageBoxResult.OK)e.Cancel=true;};
   window.Closed+=(s,e)=>{closed=true;timer.Stop();session.Dispose();};
   window.PreviewKeyDown+=(s,e)=>{
    if(Keyboard.Modifiers==ModifierKeys.Control){
     if(e.Key==Key.S)Save(false,false);
     else if(e.Key==Key.Z)History(false);
     else if(e.Key==Key.Y)History(true);
     else if(e.Key==Key.Enter)Queue(1);else return;
     e.Handled=true;
    }
   };
   Layout();Refresh();Queue(1);
  }
  public void Show(){window.ShowDialog();}
  Avalon.TextEditor ShaderBox(bool locked){
   var box=new Avalon.TextEditor{Background=Color(well),Foreground=Color(ink),LineNumbersForeground=Color(muted),FontFamily=new FontFamily("Consolas"),FontSize=14,Padding=Gap(8),ShowLineNumbers=true,SyntaxHighlighting=Syntax("surface.glsl"),IsReadOnly=locked};
   box.Options.HighlightCurrentLine=true;box.Options.IndentationSize=4;return box;
  }
  void Layout(){
   var e=compiler.Entry;
   var top=new WrapPanel();
   foreach(var c in new UIElement[]{Block(LabelIcon("Object",e.Title+"    /    "+e.Stage+"   #"+e.Slot+"    ",gold),panel,3),Btn("Save",()=>Save(false,false),true),Btn("Save variant…",()=>Save(true,false)),Btn("Save preset…",()=>Save(true,true)),Btn("Undo",()=>History(false)),Btn("Redo",()=>History(true)),Btn("Reset",()=>Set(compiler.Default())),Btn("A",()=>Switch(0)),Btn("B",()=>Switch(1)),Btn("Store A",()=>Store(0)),Btn("Store B",()=>Store(1)),Btn("Compile    Ctrl+Enter",()=>Queue(1),true)})top.Children.Add(c);
   Docked(root,Block(top,panel,6));
   var bottom=new StackPanel();
   bottom.Children.Add(message);message.TextWrapping=TextWrapping.Wrap;message.MaxHeight=62;message.Cursor=Cursors.Hand;
   message.MouseLeftButtonUp+=(s,a)=>Jump();
   Docked(root,Block(bottom,well,6),Dock.Bottom);
   var main=Columns(-1,5,338);root.Children.Add(main);Cell(main,workspace,0);Cell(main,Divider(),1);
   var right=new DockPanel();Docked(right,Block(Text("Inspector    /    Material",gold),panel,8));right.Children.Add(Scroll(inspector));Cell(main,Block(right,well,4),2);
   var models=Menu();
   for(int k=0;k<compiler.Archive.Models.Count;k++){
    int j=k;var m=compiler.Archive.Models[j];
    if(m.Count>0&&m.Count<=300000)MenuItem(models,"#"+j+"    "+compiler.Archive.Slots[m.Slot].Name+"    ·    "+m.Count/3+" tris",()=>Shape(j));
   }
   Docked(workspace,Block(Row(Btn("World",()=>Shape(-3)),Btn("Sphere",()=>Shape(-1)),Btn("Cube",()=>Shape(-2)),Drop("Model  ▾",models),Btn("Orbit reset",()=>{yaw=.35;pitch=.16;Queue(1);}),Text("   Seed 1070    ·    Day 150    ·    12:00",muted,12)),well,3));
   var grid=new Grid();
   grid.RowDefinitions.Add(new RowDefinition{Height=new GridLength(5,GridUnitType.Star),MinHeight=155});
   grid.RowDefinitions.Add(new RowDefinition{Height=new GridLength(5)});
   grid.RowDefinitions.Add(new RowDefinition{Height=new GridLength(4,GridUnitType.Star),MinHeight=155});
   workspace.Children.Add(grid);
   var view=new DockPanel{Background=Color(edge)};
   var stats=new StackPanel();stats.Children.Add(statsA);stats.Children.Add(statsB);Docked(view,Block(stats,well,4),Dock.Bottom);
   view.Children.Add(image);Cell(grid,view,0);Cell(grid,Divider(true),0,1);
   image.MouseLeftButtonDown+=(s,a)=>{if(shape==-3)return;orbit=a.GetPosition(image);image.CaptureMouse();};
   image.MouseMove+=(s,a)=>{if(!orbit.HasValue)return;var p=a.GetPosition(image);yaw+=(p.X-orbit.Value.X)*.012;pitch=Math.Max(-1.55,Math.Min(1.55,pitch+(p.Y-orbit.Value.Y)*.012));orbit=p;if(busy)again=true;else if(!timer.IsEnabled)Queue(8);};
   image.MouseLeftButtonUp+=(s,a)=>{orbit=null;image.ReleaseMouseCapture();};
   image.LostMouseCapture+=(s,a)=>orbit=null;
   var lower=new DockPanel();Cell(grid,lower,0,2);
   tabs=new[]{Btn("Shader Graph",()=>Page(0)),Btn("Fragment",()=>Page(1)),Btn("Vertex   ·   read only",()=>Page(2)),Btn("Generated GLSL",()=>Page(3))};
   Docked(lower,Block(Row(tabs),panel,3));lower.Children.Add(lowerPanel);
   InitGraph();Page(0);
  }
  void Shape(int n){shape=n;statsA.Text=statsB.Text="";Queue(5);}
  void Page(int n){
   tab=n;owner.Active(tabs,n);lowerPanel.Children.Clear();
   if(n==3){try{string note;generated.Text=compiler.Generate(doc,out note);}catch(Exception err){generated.Text=err.Message;}}
   lowerPanel.Children.Add(n==0?(UIElement)graphPanel:n==1?fragment:n==2?vertex:generated);
  }
  void Jump(){
   var m=Regex.Match(message.Text,@"surface.f.glsl:(\d+)");
   if(!m.Success)return;
   int line=int.Parse(m.Groups[1].Value);Page(line>fragment.LineCount?3:1);
   var box=tab==1?fragment:generated;
   line=Math.Min(line,box.LineCount);box.ScrollToLine(line);box.TextArea.Caret.Line=line;box.Focus();
  }
  void Title(){window.Title="ARQ Material Studio    /    "+(path==null?compiler.Entry.Title:Path.GetFileName(path))+(saved==doc.Encode()?"":"  *")+"    /    "+(channel==0?"A":"B")+"    /    "+(shape==-3?"World":shape==-2?"Cube":shape==-1?"Sphere":"Model #"+shape);}
  void Queue(int delay=310){
   serial++;timer.Stop();timer.Interval=TimeSpan.FromMilliseconds(delay);timer.Start();Title();
  }
  async void Preview(){
   if(closed)return;if(busy){again=true;return;}
   int id=serial;busy=true;var snapshot=doc.Copy();double y=yaw,p=pitch;int model=shape;
   message.Text="Compiling / rendering    ·    "+compiler.Entry.Stage;message.Foreground=Color(muted);
   try{
    var snap=await Task.Run(()=>session.Render(snapshot,model,y,p,model==-3?5:1));
    if(!closed&&id==serial){
     if(tab==3)Page(3);
     message.ToolTip=null;lastGood=snapshot.Encode();image.Source=snap.Image;
     var stats=channel==0?statsA:statsB;stats.Foreground=Color(mint);stats.Text=(channel==0?"A     ":"B     ")+snap.Info;
     (channel==0?statsB:statsA).Foreground=Color(muted);
     message.Text="Vulkan    /    "+(model==-3?"World   ·   5 frames":"Drag to orbit   ·   synthetic surface inputs")+"    /    "+snap.Info;
     var save=finishSave;finishSave=null;if(save!=null&&pendingSave==lastGood)save();
    }
   }catch(Exception e){if(!closed&&id==serial)Error(e);}
   finally{busy=false;if(again&&!closed){again=false;Queue(1);}}
  }
  void Error(Exception err){finishSave=null;message.Text=err.Message+"    ·    Last valid preview retained";message.ToolTip=err.Message;message.Foreground=Color("#FFA496");}
  void Record(string before){
   if(before==doc.Encode())return;
   undo.Add(before);if(undo.Count>60)undo.RemoveAt(0);redo.Clear();Title();
  }
  void Change(Action f,bool refresh=true,bool render=true){
   string before=doc.Encode();
   try{f();compiler.Validate(doc);Record(before);if(refresh)Refresh();if(render)Queue();else serial++;}
   catch(Exception e){doc=Look.Decode(before);Refresh();Error(e);}
  }
  void Set(Look state){Change(()=>doc=state.Copy());}
  void Store(int ch){snapshots[ch]=doc.Copy();channel=ch;Queue(5);}
  void Switch(int ch){
   if(channel==ch){Queue(1);return;}
   snapshots[channel]=doc.Copy();channel=ch;Set(snapshots[ch]);
  }
  void History(bool forward){
   var a=forward?redo:undo;var b=forward?undo:redo;if(a.Count==0)return;
   b.Add(doc.Encode());doc=Look.Decode(a.Last());a.RemoveAt(a.Count-1);Refresh();Queue();
  }
  void Refresh(){
   sync=true;string src=doc.Draft==""?compiler.Fragment:doc.Draft;if(fragment.Text!=src)fragment.Text=src;sync=false;
   Title();Inspect();DrawGraph();if(tab==3)Page(3);
  }
  void Save(bool another,bool preset){
   // Only persist a complete revision that has passed the Vulkan preview.
   try{
    if(doc.Encode()!=lastGood){pendingSave=doc.Encode();finishSave=()=>Save(another,preset);message.Text="Checking material before saving…";Queue(1);return;}
    string file=path,root=MaterialRoot(owner.project);
    if(another||file==null){
     string ext=preset?".arqlook":".arqmat";
     var dialog=new Microsoft.Win32.SaveFileDialog{InitialDirectory=root,DefaultExt=ext,Filter="Material Studio|*"+ext};
     if(dialog.ShowDialog(window)!=true)return;
     file=Project.Local(root,dialog.FileName);
     if(!file.EndsWith(ext)||Path.GetDirectoryName(file)!=root||File.Exists(file))throw new IOException("Choose a new name inside the materials folder");
    }
    SaveLook(root,file,compiler.Root,doc,saved);
    path=file;saved=doc.Encode();Title();message.Text="Saved   /   "+file;
   }catch(Exception e){Error(e);}
  }
 }
}
