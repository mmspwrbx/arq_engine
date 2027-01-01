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

using ICSharpCode.AvalonEdit.Highlighting;
using ICSharpCode.AvalonEdit.Highlighting.Xshd;
using ICSharpCode.AvalonEdit.Search;
using System.Xml;
partial class Studio{
 sealed class Tab {
  public string File,Disk; public Avalon.TextEditor Box;public Button Head;public int Version;public bool External;
  public bool Dirty {get{return Box.Text!=Disk;}}
 }
 readonly List<Tab> docs=new List<Tab>();
 Tab active;
 Tab CurrentTab(){return active;}
 TreeView files;
 Grid pages;
 StackPanel titles;
 TextBox find,replace,line;
 TextBlock analyzerStatus,cursorLocation;
 DispatcherTimer sync;
 bool inCode;
 string folder;
 static bool Editable(string f){return new[]{".rs",".glsl",".toml",".json",".md"}.Contains(Path.GetExtension(f).ToLowerInvariant());}
 static IEnumerable<string> Files(string dir){
  if(!Directory.Exists(dir))yield break;
  foreach(string path in Directory.EnumerateFileSystemEntries(dir).OrderBy(a=>a)){
   var attr=File.GetAttributes(path);if((attr&FileAttributes.ReparsePoint)!=0)continue;
   if((attr&FileAttributes.Directory)!=0){
    if(new[]{".git","target","dist","vendor","source","node_modules"}.Contains(Path.GetFileName(path)))continue;
    foreach(var f in Files(path))yield return f;
   }else yield return path;
  }
 }
 FrameworkElement CodePanel(){
  var g=Columns(185,6,-1);g.ColumnDefinitions[0].MinWidth=110;g.ColumnDefinitions[2].MinWidth=260;
  var nav=new DockPanel{Background=Color(panel)};Cell(g,nav,0);Cell(g,Divider(),1);
  Docked(nav,Block(Row(Text("  Scripts    "),ActionIcon("Reload","","Refresh scripts",Tree)),panel,4));
  files=new TreeView{Background=Color(panel),Foreground=Color(ink),BorderThickness=Gap(0),Padding=Gap(5)};
  nav.Children.Add(files);
  var view=new DockPanel{Background=Color(well)};Cell(g,view,2);
  titles=Row();Docked(view,new ScrollViewer{Content=titles,HorizontalScrollBarVisibility=ScrollBarVisibility.Auto,VerticalScrollBarVisibility=ScrollBarVisibility.Disabled,MinHeight=30});
  find=Box("");find.Width=145;replace=Box("");replace.Width=122;line=Box("");line.Width=64;
  find.KeyDown+=(s,e)=>{if(e.Key==Key.Enter)Next();};line.KeyDown+=(s,e)=>{if(e.Key==Key.Enter)Jump();};
  Docked(view,Block(new WrapPanel{Children={find,Btn("Find next",Next),replace,Btn("Replace",Replace),Btn("All",ReplaceAll),line,Btn("Go",Jump),
   Btn("Complete",()=>Query("completion")),Btn("Hover",()=>Query("hover")),Btn("Definition",()=>Query("definition"))}},panel,4));
  analyzerStatus=Text("Rust analyzer   /   starting",mint,12);cursorLocation=Text("",muted,12);
  Docked(view,Block(Row(analyzerStatus,cursorLocation),panel,4),Dock.Bottom);
  pages=new Grid();view.Children.Add(pages);
  return g;
 }
 void Tree(){
  if(project==null)return;files.Items.Clear();var map=new Dictionary<string,ItemsControl>{{project.Root,files}};
  foreach(string f in Files(project.Source).Where(Editable).Concat(new[]{project.Root+@"\Cargo.toml",project.Root+@"\project.arq.toml"})){
   var parent=project.Root;var parts=Project.Relative(project.Root,f).Split('/');
   for(int i=0;i<parts.Length;i++){
    var path=Path.Combine(parent,parts[i]);
    if(!map.ContainsKey(path)){
     bool dir=i<parts.Length-1;
     var node=new TreeViewItem{Header=LabelIcon(dir?"Folder":"Script",parts[i]),IsExpanded=path==project.Source,Padding=Gap(3),Foreground=Color(ink)};
     if(!dir){string file=path;node.Selected+=(s,e)=>{Go(file,0,0);e.Handled=true;};}
     map[parent].Items.Add(node);map.Add(path,node);
    }
    parent=path;
   }
  }
 }
 void InitCode(){
  if(inCode)return;inCode=true;Tree();StartAnalyzer();Go(Path.Combine(project.Source,"main.rs"),1,1);
  sync=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(400)};sync.Tick+=(s,e)=>UpdateFiles();sync.Start();
 }
 void CloseCode(){
  if(sync!=null)sync.Stop();sync=null;inCode=false;docs.Clear();active=null;End(server);server=null;ready=false;requests.Clear();changes.Clear();reports.Clear();serverErrors.Clear();buildMessages.Clear();
 }
 void UpdateFiles(){
  foreach(var tab in docs.ToArray()){
   if(!File.Exists(tab.File)){tab.External=true;tab.Head.Content="!  "+Path.GetFileName(tab.File);continue;}
   string data;
   try{data=File.ReadAllText(tab.File,Utf);}catch(IOException){continue;}
   if(data!=tab.Disk&&!tab.External){
    if(tab.Dirty){tab.External=true;tab.Head.Content="!  "+Path.GetFileName(tab.File);Notify("External change   /   "+tab.File+"   ·   Save to resolve");}
    else{tab.Disk=data;tab.Box.Text=data;Notify("Reloaded   /   "+tab.File);}
   }
   if(changes.Remove(tab))DidChange(tab);
  }
  if(active!=null)cursorLocation.Text="        Ln "+active.Box.TextArea.Caret.Line+"    Col "+active.Box.TextArea.Caret.Column+"     UTF-8     "+Project.Relative(project.Root,active.File);
 }
 static IHighlightingDefinition Syntax(string file){
  var ext=Path.GetExtension(file);bool toml=ext==".toml",md=ext==".md";
  string comment=toml?"#":"//";
  var xml=@"<SyntaxDefinition name='ARQ' xmlns='http://icsharpcode.net/sharpdevelop/syntaxdefinition/2008'><RuleSet>
   <Span foreground='#7A938D' begin='"+comment+@"' />
   <Span foreground='#B6CD8B' begin='&quot;' end='&quot;' />
   <Rule foreground='#E5A76D'>\b[0-9][0-9._]*</Rule>
   <Rule foreground='#BD9DF4'>\b(fn|pub|crate|let|mut|if|else|use|mod|impl|Self|as|for|while|match|where|struct|enum|trait|const|uniform|void|return|in|out|layout|true|false|unsafe|static|async|move|extern|type|loop|break|continue|ref|super|dyn|self)\b</Rule>
   <Rule foreground='#65CFC2'>\b([A-Z]\w*|bool|f32|f64|i32|usize|u32|[iub]?vec[234]|mat[234]|sampler2D(Array|Shadow)?|float|uint|int|discard|flat|smooth)\b</Rule>
   <Rule foreground='#80B8FF'>\w+(?=\s*[(!])</Rule>"+
   (md?@"<Rule foreground='#FFBC65'>^#+.*</Rule><Rule foreground='#91D5D4'>\x60[^\x60]*\x60</Rule>":"")+
   (toml?@"<Rule foreground='#FFBC65'>^\[.+\]</Rule><Rule foreground='#82CAFF'>[\w-]+(?=\s*=)</Rule>":"")+
   "</RuleSet></SyntaxDefinition>";
  using(var reader=XmlReader.Create(new StringReader(xml)))return HighlightingLoader.Load(reader,HighlightingManager.Instance);
 }
 void Go(string path,int ln,int col){
  if(project==null||!File.Exists(path)||!Editable(path))return;
  path=Project.Local(project.Root,path);
  if(activeWorkspace!=2)Workspace(2);
  var tab=docs.FirstOrDefault(x=>x.File==path);
  if(tab==null){
   if(new FileInfo(path).Length>4000000){Notify("File exceeds editor size limit");return;}
   var box=new Avalon.TextEditor{Background=Color(well),Foreground=Color(ink),LineNumbersForeground=Color("#778597"),FontFamily=new FontFamily("Consolas"),FontSize=14,Padding=Gap(8),ShowLineNumbers=true,SyntaxHighlighting=Syntax(path)};
   if(path.EndsWith(".glsl",StringComparison.OrdinalIgnoreCase)&&path.StartsWith(project.Assets+"\\",StringComparison.OrdinalIgnoreCase)){box.IsReadOnly=true;box.ToolTip="Packed shader source. Edit a draft from materials in FileSystem.";}
   box.Options.IndentationSize=4;box.Options.ConvertTabsToSpaces=true;box.Options.HighlightCurrentLine=true;
   box.TextArea.IndentationStrategy=new ICSharpCode.AvalonEdit.Indentation.CSharp.CSharpIndentationStrategy(box.Options);
   tab=new Tab{File=path,Box=box,Disk=File.ReadAllText(path,Utf)};box.Text=tab.Disk;
   var t=tab;t.Head=Btn(Path.GetFileName(path),()=>Go(path,0,0));
   var container=Row(t.Head,Btn("×",()=>CloseTab(t)));t.Head.Tag=container;
   box.TextChanged+=(s,e)=>{t.Head.Content=(t.Dirty?"●  ":"")+Path.GetFileName(t.File);changes.Add(t);};
   box.TextArea.TextEntered+=(s,e)=>{if(e.Text==".")Query("completion");};
   box.MouseHover+=(s,e)=>{var p=box.GetPositionFromPoint(e.GetPosition(box));if(p.HasValue&&t==active)Query("hover",p.Value.Line-1,p.Value.Column-1);};
   titles.Children.Add(container);docs.Add(t);pages.Children.Add(box);DidOpen(t);
  }
  active=tab;AnalyzerStatus();
  foreach(var d in docs){d.Head.Foreground=Color(d==tab?gold:muted);d.Box.Visibility=d==tab?Visibility.Visible:Visibility.Collapsed;}
  if(ln>0){ln=Math.Min(tab.Box.LineCount,ln);tab.Box.TextArea.Caret.Line=ln;tab.Box.TextArea.Caret.Column=Math.Max(1,col);tab.Box.ScrollToLine(ln);}
  tab.Box.Focus();
 }
 bool Save(Tab tab){
  if(tab==null)return true;
  if(tab.File.EndsWith(".glsl",StringComparison.OrdinalIgnoreCase)&&tab.Dirty&&tab.File.StartsWith(project.Assets+"\\",StringComparison.OrdinalIgnoreCase)){Notify("Packed shader sources are protected. Use a material fragment draft.");return false;}
  if(!File.Exists(tab.File)||File.ReadAllText(tab.File,Utf)!=tab.Disk){
   var choice=MessageBox.Show("File changed on disk. Overwrite? No reloads the external file.","ARQ Editor",MessageBoxButton.YesNoCancel);
   if(choice==MessageBoxResult.Cancel)return false;
   if(choice==MessageBoxResult.No){if(File.Exists(tab.File)){tab.Box.Text=tab.Disk=File.ReadAllText(tab.File,Utf);tab.External=false;}return false;}
  }
  if(!tab.Dirty&&!tab.External)return true;
  Project.Local(project.Root,tab.File);
  var temp=project.Work+@"\"+Guid.NewGuid()+".new";File.WriteAllText(temp,tab.Box.Text,Utf);
  if(File.Exists(tab.File))File.Replace(temp,tab.File,null);else File.Move(temp,tab.File);
  tab.Disk=tab.Box.Text;tab.Head.Content=Path.GetFileName(tab.File);tab.External=false;DidChange(tab);
  if(ready&&Rust(tab))Tell("textDocument/didSave",new{textDocument=Identifier(tab)});Notify("Saved   /   "+tab.File);return true;
 }
 void SaveCode(){Save(active);}
 bool SaveAll(){return docs.Where(t=>t.Dirty).All(Save);}
 bool MayClose(Tab t){
  if(!t.Dirty)return true;
  var result=MessageBox.Show("Save edits to "+Path.GetFileName(t.File)+"?","ARQ Editor",MessageBoxButton.YesNoCancel);
  return result==MessageBoxResult.No||result==MessageBoxResult.Yes&&Save(t);
 }
 bool CheckTabs(){return docs.All(MayClose);}
 void CloseTab(Tab t){
  if(!MayClose(t))return;
  if(ready&&Rust(t))Tell("textDocument/didClose",new{textDocument=Identifier(t)});
  docs.Remove(t);pages.Children.Remove(t.Box);titles.Children.Remove((UIElement)t.Head.Tag);changes.Remove(t);
  if(active==t){active=null;AnalyzerStatus();if(docs.Count>0)Go(docs.Last().File,0,0);}
 }
 void Next(){
  if(active==null||find.Text=="")return;var b=active.Box;
  int i=b.Text.IndexOf(find.Text,b.SelectionStart+b.SelectionLength,StringComparison.Ordinal);
  if(i<0)i=b.Text.IndexOf(find.Text,StringComparison.Ordinal);
  if(i>=0){b.Select(i,find.Text.Length);b.ScrollToLine(b.Document.GetLineByOffset(i).LineNumber);b.Focus();}
 }
 void Replace(){if(active!=null&&find.Text!=""&&active.Box.SelectedText==find.Text)active.Box.SelectedText=replace.Text;Next();}
 void ReplaceAll(){if(active!=null&&find.Text!=""){var b=active.Box;b.Document.Replace(0,b.Text.Length,b.Text.Replace(find.Text,replace.Text));}}
 void Jump(){int n;if(active!=null&&int.TryParse(line.Text,out n)&&n>0)Go(active.File,n,1);}
 void CodeKey(KeyEventArgs e,bool ctrl){
  if(ctrl&&(e.Key==Key.F||e.Key==Key.H)){find.Focus();find.SelectAll();}
  else if(ctrl&&e.Key==Key.G)line.Focus();
  else if(ctrl&&e.Key==Key.Space)Query("completion");
  else if(e.Key==Key.F12)Query("definition");
  else if(ctrl&&e.Key==Key.W&&active!=null)CloseTab(active);
  else return;e.Handled=true;
 }
}
