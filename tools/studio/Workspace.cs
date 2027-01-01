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
 Button views,gridButton;
 void BuildShell(){
  root=new DockPanel{Background=Color(bg),Margin=new Thickness(6,1,6,0)};Content=root;Zoom(scale);
  tabsKey=null;materials=new string[0];activeWorkspace=0;
  var file=Menu();
  if(!sample){MenuItem(file,"New Location Prefab...",()=>PickLocation(true));MenuItem(file,"Open Location Prefab...",()=>PickLocation(false));MenuItem(file,"New Scene          Ctrl+N",()=>PickScene(true));MenuItem(file,"Open Scene       Ctrl+O",()=>PickScene(false));}
  MenuItem(file,"Save                Ctrl+S",SaveCurrent);MenuItem(file,"Quit",Close);
  var edit=Menu();MenuItem(edit,"Undo    Ctrl+Z",()=>{if(activeWorkspace==3){if(bench!=null)bench.History(false);}else if(activeWorkspace==2&&active!=null)active.Box.Undo();else Cmd("undo");});MenuItem(edit,"Redo    Ctrl+Y",()=>{if(activeWorkspace==3){if(bench!=null)bench.History(true);}else if(activeWorkspace==2&&active!=null)active.Box.Redo();else Cmd("redo");});MenuItem(edit,"Duplicate     Ctrl+D",()=>Cmd("duplicate"));MenuItem(edit,"Delete",()=>Cmd("delete"));
  var view=Menu();MenuItem(view,"Default theme",()=>Theme(false));MenuItem(view,"Gray theme",()=>Theme(true));
  MenuItem(view,"Increase UI scale",()=>Zoom(scale+0.1));MenuItem(view,"Decrease UI scale",()=>Zoom(scale-0.1));MenuItem(view,"Reset scale   100%",()=>Zoom(1));MenuItem(view,"Reset layout",ResetDocks);
  var proj=Menu();MenuItem(proj,"Project Manager",Manager);MenuItem(proj,"New Project",Create);MenuItem(proj,"Open Project",Pick);
  if(!sample&&project.Preview=="")MenuItem(proj,"Choose world provider...",Provider);
  if(provider!=null)MenuItem(proj,"Rebuild preview",()=>Build("build",provider,true,()=>StartPreview(header[5].StartsWith("1 "))));
  var tools=Menu();
  if(!sample){MenuItem(tools,"Check",()=>BuildUser("check"));MenuItem(tools,"Build    Ctrl+B",()=>BuildUser("build"));}
  MenuItem(tools,"Play    F5",Run);MenuItem(tools,"Stop    F8",Stop);
  var help=Menu();MenuItem(help,"Controls",()=>MessageBox.Show("RMB + WASD   Fly     Q/E   Height     Shift   Fast\nW / E / R   Move / rotate / scale      F   Frame selection\nCtrl+D   Duplicate      Del   Delete      Ctrl+Z/Y   Undo / redo\nScript    Ctrl+F / H / G, Ctrl+Space, F12, Ctrl+S\nOpen only trusted local projects. Rust builds can execute code.","ARQ Editor"));
  MenuItem(help,"Third-party notices",()=>MessageBox.Show(File.ReadAllText(Kit+@"\Godot-LICENSE.txt")+"\nAvalonEdit · MIT · AlphaSierraPapa for the SharpDevelop Team. See AvalonEdit-LICENSE.txt.","Editor UI  /  Godot 4.5.1"));
  var top=Columns(-1,-.55,-1);top.Margin=new Thickness(2,3,2,6);
  var brand=Icon("ARQ",17,ink);brand.Margin=new Thickness(4,0,9,0);
  var menus=Row(brand,Drop("Scene",file),Drop("Project",proj),Drop("Edit",edit),Drop("Debug",tools),Drop("Editor",view),Drop("Help",help));
  foreach(Button b in menus.Children.OfType<Button>()){b.Background=Color(bg);b.Padding=new Thickness(7,3,7,3);}
  Cell(top,menus,0);
  spaces=new[]{ActionIcon("Node3D","3D","3D viewport   F7",()=>Workspace(0)),ActionIcon("Script","Script","Script Editor   F6",()=>Workspace(2)),ActionIcon("Object","Material","Material Studio   F9",MaterialTab)};
  if(sample||project.Preview=="")spaces[2].Visibility=Visibility.Collapsed;
  if(sample)spaces[1].Visibility=Visibility.Collapsed;
  var main=Row(spaces);main.HorizontalAlignment=HorizontalAlignment.Center;Cell(top,main,1);
  playControl=ActionIcon("Play","","Play   F5",Run);halt=ActionIcon("Stop","","Stop or cancel build   F8",Stop);
  var run=Row(ActionIcon("Save","","Save   Ctrl+S",()=>{SaveCurrent();}),playControl,halt);
  if(!sample)run.Children.Add(Btn("Build",()=>BuildUser("build")));
  run.HorizontalAlignment=HorizontalAlignment.Right;Cell(top,run,2);Docked(root,top);UpdateRun();
  status=Text("Ready",muted,12);camera=Text("",muted,12);load=Text("",gold,12);
  layout=Columns(270,6,-1,6,318);Cell(layout,Divider(),1);Cell(layout,Divider(),3);
  sidebar=new Grid();Cell(layout,sidebar,0);
  sidebar.RowDefinitions.Add(new RowDefinition{MinHeight=95});sidebar.RowDefinitions.Add(new RowDefinition{Height=new GridLength(6)});sidebar.RowDefinitions.Add(new RowDefinition{MinHeight=95});Cell(sidebar,Divider(true),0,1);
  work=new Grid();Cell(layout,work,2);
  work.RowDefinitions.Add(new RowDefinition{MinHeight=175});work.RowDefinitions.Add(new RowDefinition());work.RowDefinitions.Add(new RowDefinition());
  var center=new DockPanel();Cell(work,center,0);
  tabs=Row();Docked(center,new ScrollViewer{Content=tabs,HorizontalScrollBarVisibility=ScrollBarVisibility.Auto,VerticalScrollBarVisibility=ScrollBarVisibility.Disabled});
  var deck=new Grid();center.Children.Add(deck);
  viewport=new DockPanel{Background=Color(well)};deck.Children.Add(viewport);
  modes=new[]{ActionIcon("ToolMove","","Move   W",()=>Tool(0)),ActionIcon("ToolRotate","","Rotate   E",()=>Tool(1)),ActionIcon("ToolScale","","Scale   R",()=>Tool(2))};
  var bar=new DockPanel();Docked(bar,Row(modes),Dock.Left);
  var sites=Menu();foreach(var id in new[]{"Forest","Lake","Ridge"}){var t=id;MenuItem(sites,t,()=>{site=t.ToLowerInvariant();StartPreview(true);});}
  views=Drop("View",sites);
  gridButton=ActionIcon("Grid","","Toggle grid",()=>{grid=!grid;Send(preview,grid?"grid\t1":"grid\t0");gridButton.Background=Color(grid?hot:panel);});
  Docked(bar,Row(gridButton,ActionIcon("CenterView","","Frame selection   F",()=>Send(preview,"focus")),Btn("Home",()=>Send(preview,"home")),views),Dock.Left);
  load.HorizontalAlignment=HorizontalAlignment.Right;bar.Children.Add(load);Docked(viewport,Block(bar,panel,4));
  var native=new System.Windows.Forms.Integration.WindowsFormsHost();surface=new Forms.Panel{BackColor=System.Drawing.Color.FromArgb(25,29,36)};native.Child=surface;
  viewport.Children.Add(native);code=CodePanel();deck.Children.Add(code);
  materialDeck=new Grid{Background=Color(well)};deck.Children.Add(materialDeck);
  var left=new DockPanel();var actions=new DockPanel{Margin=new Thickness(0,0,0,4)};
  var add=Menu();if(!sample)MenuItem(add,"Procedural World",AddWorld);
  for(int n=0;n<meshNames.Length;n++){int j=n;MenuItem(add,meshNames[j],()=>SpawnProp(j));}
  Docked(actions,Popup("Add","","Add node",add),Dock.Left);
  search=Box("");search.ToolTip="Filter nodes by name, group or ID";search.TextChanged+=(s,e)=>RefreshTree();
  Docked(actions,Block(Icon("Search"),panel,5),Dock.Right);actions.Children.Add(search);Docked(left,actions);
  hierarchy=new StackPanel();var tree=Scroll(hierarchy);tree.ContextMenu=add;left.Children.Add(Block(tree,well,4));
  inspector=new StackPanel{Margin=Gap(4)};
  var rightHost=new Grid();materialDetails=new Grid();sceneDetails=Scroll(inspector);rightHost.Children.Add(sceneDetails);rightHost.Children.Add(materialDetails);
  docks=new[]{DockArea(0,"Scene",left),DockArea(1,"FileSystem",ResourceTree()),DockArea(2,"Inspector",rightHost)};
  ArrangeDocks();Sizes();OutputPanel();root.Children.Add(layout);
  Workspace(0);Tool(0);Notify("Ready    ·    Hold right mouse + WASD to fly");RefreshAssets();
 }
}
