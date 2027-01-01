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
// Godot EditorDockManager / EditorBottomPanel, adapted to three persistent slots.
partial class Studio{
 Grid sidebar;
 DockPanel[] docks;
 int[] slots={0,1,2};
 string[] locations={"Upper left","Lower left","Right"};
 double leftWidth=270,rightWidth=318,split=.48,lowerHeight=175;
 static string layoutPath {get{return Path.Combine(StateDir,"layout.txt");}}
 void ReadLayout(){
  if(!File.Exists(layoutPath))return;
  var data=File.ReadAllText(layoutPath).Split(' ');if(data.Length!=9&&data.Length!=10)return;
  double fraction;if(data.Length==10&&double.TryParse(data[9],out fraction)&&fraction>=.12&&fraction<=.88)materialSplit=fraction;
  var values=new double[9];
  for(int i=0;i<9;i++)if(!double.TryParse(data[i],out values[i])||double.IsNaN(values[i])||double.IsInfinity(values[i]))return;
  var order=values.Take(3).Select(v=>(int)v).ToArray();
  if(!order.OrderBy(v=>v).SequenceEqual(new[]{0,1,2}))return;
  slots=order;leftWidth=values[3];rightWidth=values[4];split=values[5];lowerHeight=values[6];lowerTab=(int)values[7];gray=values[8]==1;
  Theme(gray);
 }
 void SaveLayout(){
  if(layout==null||sidebar==null||!layout.IsLoaded)return;
  leftWidth=layout.ColumnDefinitions[0].ActualWidth;rightWidth=layout.ColumnDefinitions[4].ActualWidth;
  split=sidebar.RowDefinitions[0].ActualHeight/Math.Max(1,sidebar.ActualHeight-6);
  if(work.RowDefinitions[2].ActualHeight>0)lowerHeight=work.RowDefinitions[2].ActualHeight;
  File.WriteAllText(layoutPath,String.Join(" ",slots)+" "+String.Join(" ",new[]{leftWidth,rightWidth,split,lowerHeight,lowerTab,gray?1:0,materialSplit}));
 }
 void Sizes(){
  var cols=layout.ColumnDefinitions;
  double room=Math.Max(450,Width/scale-410),ratio=Math.Min(1,room/Math.Max(1,leftWidth+rightWidth));
  cols[0].MinWidth=215;cols[4].MinWidth=215;cols[2].MinWidth=330;
  cols[0].Width=new GridLength(Math.Max(215,leftWidth*ratio));
  cols[4].Width=new GridLength(Math.Max(215,rightWidth*ratio));
  split=Math.Max(.15,Math.Min(.85,split));
  sidebar.RowDefinitions[0].Height=new GridLength(split,GridUnitType.Star);
  sidebar.RowDefinitions[2].Height=new GridLength(1-split,GridUnitType.Star);
 }
 void ResetDocks(){slots=new[]{0,1,2};leftWidth=270;rightWidth=318;split=.48;lowerHeight=175;Sizes();ArrangeDocks();SwitchBottom(0);}
 void ArrangeDocks(){
  foreach(var d in docks){sidebar.Children.Remove(d);layout.Children.Remove(d);}
  Cell(sidebar,docks[slots[0]],0);Cell(sidebar,docks[slots[1]],0,2);Cell(layout,docks[slots[2]],4);
 }
 void Swap(int id,int to){
  int from=Array.IndexOf(slots,id);if(from==to)return;
  slots[from]=slots[to];slots[to]=id;ArrangeDocks();
 }
 DockPanel DockArea(int id,string name,UIElement body){
  var area=new DockPanel{Background=Color(panel),Margin=Gap(0)};
  var menu=Menu();
  for(int i=0;i<3;i++){int j=i;MenuItem(menu,"Dock   /   "+locations[i],()=>Swap(id,j));}
  MenuItem(menu,"Reset layout",ResetDocks);
  var bar=new DockPanel{Background=Color(bg),ContextMenu=menu,Cursor=Cursors.SizeAll,ToolTip="Drag to another dock or right-click to move"};
  var options=Popup("GuiTabMenu","","Dock options",menu);options.Background=Color(bg);
  Docked(bar,options,Dock.Right);
  var label=Block(Text(" "+name+" "),panel,6);label.HorizontalAlignment=HorizontalAlignment.Left;
  bar.Children.Add(label);
  Point anchor=new Point();bool down=false;
  bar.PreviewMouseLeftButtonDown+=(s,e)=>{anchor=e.GetPosition(this);down=true;};
  bar.MouseMove+=(s,e)=>{
   if(!down||e.LeftButton!=MouseButtonState.Pressed||(e.GetPosition(this)-anchor).Length<6)return;
   down=false;DragDrop.DoDragDrop(bar,new DataObject("ARQ.Dock",id),DragDropEffects.Move);
  };
  bar.PreviewMouseLeftButtonUp+=(s,e)=>down=false;
  area.AllowDrop=true;
  area.PreviewDragOver+=(s,e)=>{if(e.Data.GetDataPresent("ARQ.Dock")){e.Effects=DragDropEffects.Move;bar.Background=Color(hot);e.Handled=true;}};
  area.DragLeave+=(s,e)=>bar.Background=Color(bg);
  area.PreviewDrop+=(s,e)=>{bar.Background=Color(bg);if(e.Data.GetDataPresent("ARQ.Dock")){Swap((int)e.Data.GetData("ARQ.Dock"),Array.IndexOf(slots,id));e.Handled=true;}};
  Docked(area,bar);area.Children.Add(Block(body,panel,4));return area;
 }
 ListBox problems;
 TextBlock metrics;
 Button halt;
 Stopwatch watch=new Stopwatch();
 bool primed;
 void SampleFrames(){
  double interval=watch.Elapsed.TotalMilliseconds/30;watch.Restart();
  if(!primed){primed=true;return;}
  if(Alive(preview)&&interval>0)metrics.Text=String.Format("Viewport     {0:F1} fps     /     {1:F2} ms per frame     /     {2:F0} MiB working set\n30-frame average including IPC     ·     {3} placed entities",1000/interval,interval,preview.WorkingSet64/1048576.0,objects.Length);
 }
 void Problem(string text,TextBlock source){
  var b=Text(text,muted,13);b.Foreground=source.Foreground;b.Margin=Gap(4);b.Cursor=source.Cursor;
  b.MouseLeftButtonUp+=(s,e)=>source.RaiseEvent(new MouseButtonEventArgs(Mouse.PrimaryDevice,0,MouseButton.Left){RoutedEvent=UIElement.MouseLeftButtonUpEvent});
  buildMessages.Add(b);if(buildMessages.Count>300)buildMessages.RemoveAt(0);
  RefreshProblems();
 }
 void SwitchBottom(int n){
  var rows=work.RowDefinitions;
  if(rows[2].ActualHeight>1)lowerHeight=rows[2].ActualHeight;
  lowerTab=n;Active(lower,n-1);if(n==2)RefreshProblems();
  console.Visibility=n==1?Visibility.Visible:Visibility.Collapsed;
  problems.Visibility=n==2?Visibility.Visible:Visibility.Collapsed;
  metrics.Visibility=n==3?Visibility.Visible:Visibility.Collapsed;
  rows[1].Height=new GridLength(n==0?0:6);
  rows[2].Height=new GridLength(n==0?0:Math.Min(Height/scale*.55,Math.Max(88,lowerHeight)));
  bottom.Visibility=n==0?Visibility.Collapsed:Visibility.Visible;
 }
 void OutputPanel(){
  bottom=new DockPanel{Background=Color(panel)};Cell(work,bottom,0,2);Cell(work,Divider(true),0,1);
  lower=new[]{Btn("Output",()=>SwitchBottom(lowerTab==1?0:1)),Btn("Debugger",()=>SwitchBottom(lowerTab==2?0:2)),Btn("Profiler",()=>SwitchBottom(lowerTab==3?0:3))};
  var footer=new DockPanel{Margin=Gap(3)};
  Docked(footer,Row(lower),Dock.Left);Docked(footer,camera,Dock.Right);status.Margin=new Thickness(10,0,8,0);footer.Children.Add(status);
  Docked(root,footer,Dock.Bottom);
  var box=new Grid();bottom.Children.Add(box);
  console=new ListBox();problems=new ListBox();
  foreach(var list in new[]{console,problems}){
   list.Background=Color(well);list.BorderThickness=Gap(0);list.FontFamily=new FontFamily("Consolas");box.Children.Add(list);
  }
  metrics=Text("Waiting for camera samples from the world adapter.",mint,15);metrics.Margin=Gap(16);box.Children.Add(metrics);
  SwitchBottom(Math.Max(0,Math.Min(3,lowerTab)));
 }
 void UpdateRun(){
  if(halt==null)return;
  halt.IsEnabled=playing||placement||Alive(job);halt.Opacity=halt.IsEnabled?1:.4;
  playControl.IsEnabled=!halt.IsEnabled;playControl.Opacity=playControl.IsEnabled?1:.4;
 }
}
