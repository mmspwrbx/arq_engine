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
using System.Xml;
// Port of Godot 4.5.1 EditorThemeManager, default and gray palettes.
// See icons/LICENSE.txt. Only reads the embedded subset, never project SVG.
partial class Studio {
 const string bg="#1D2229",panel="#363D4A",well="#252B34",edge="#15181E",ink="#CDCED2",muted="#A8B1C0",gold="#70BAFA",mint="#80E0AD",hot="#395575";
 static bool gray;
 static readonly Dictionary<string,SolidColorBrush> palette=new Dictionary<string,SolidColorBrush>();
 static string Tone(string key){
  if(gray)switch(key){case bg:return "#222222";case panel:return "#3D3D3D";case well:return "#2B2B2B";case edge:return "#181818";case hot:return "#405465";}
  return key;
 }
 static SolidColorBrush Color(string s){
  SolidColorBrush b;
  if(!palette.TryGetValue(s,out b))palette[s]=b=new SolidColorBrush((System.Windows.Media.Color)ColorConverter.ConvertFromString(Tone(s)));
  return b;
 }
 void Theme(bool mono){
  gray=mono;
  foreach(var pair in palette)if(!pair.Value.IsFrozen)pair.Value.Color=(System.Windows.Media.Color)ColorConverter.ConvertFromString(Tone(pair.Key));
  SaveLayout();
 }
 static readonly Dictionary<string,DrawingImage> vectors=new Dictionary<string,DrawingImage>();
 static Image Icon(string id,double size=16,string tint=null){
  string key=id+tint;
  DrawingImage image;
  if(!vectors.TryGetValue(key,out image)){
   var xml=new XmlDocument{XmlResolver=null};
   using(var stream=typeof(Studio).Assembly.GetManifestResourceStream(id+".svg"))xml.Load(stream);
   var group=new DrawingGroup();bool logo=id=="ARQ";
   if(!logo)group.Children.Add(new GeometryDrawing(Brushes.Transparent,null,new RectangleGeometry(new Rect(0,0,16,16))));
   foreach(XmlElement el in xml.GetElementsByTagName("*")){
    Func<string,string> attr=n=>el.HasAttribute(n)?el.GetAttribute(n):((XmlElement)el.ParentNode).GetAttribute(n);
    Func<string,double> num=n=>el.HasAttribute(n)?double.Parse(el.GetAttribute(n)):0;
    Geometry shape;
    switch(el.LocalName){
     case "circle":shape=new EllipseGeometry(new Point(num("cx"),num("cy")),num("r"),num("r"));break;
     case "path":shape=Geometry.Parse(el.GetAttribute("d"));break;
     case "rect":shape=new RectangleGeometry(new Rect(num("x"),num("y"),num("width"),num("height")),num("rx"),num("rx"));break;
     default:continue;
    }
    string fill=attr("fill"),stroke=attr("stroke");
    Func<string,Brush> paint=s=>s=="none"||s==""?null:s=="url(#a)"?(Brush)new LinearGradientBrush(Color("#fc7f7f").Color,Color("#8da5f3").Color,0):Color(tint??s);
    group.Children.Add(new GeometryDrawing(paint(fill),stroke==""?null:new Pen(paint(stroke),num("stroke-width")){LineJoin=PenLineJoin.Round},shape));
   }
   image=new DrawingImage(group);vectors[key]=image;
  }
  return new Image{Source=image,Height=size,Width=id=="ARQ"?size*584/203:size,VerticalAlignment=VerticalAlignment.Center};
 }
 static FrameworkElement LabelIcon(string icon,string title,string color=ink){
  return Row(Icon(icon,16,icon=="Folder"?gold:null),Text("  "+title,color,14));
 }
 static Button ActionIcon(string icon,string title,string tip,Action action){
  var b=Btn("",action);b.Content=title==""?(UIElement)Icon(icon):LabelIcon(icon,title);
  b.Padding=new Thickness(7,3,7,3);b.ToolTip=tip;System.Windows.Automation.AutomationProperties.SetName(b,tip);return b;
 }
 static Button Popup(string icon,string title,string tip,ContextMenu menu){
  var b=Drop("",menu);b.Content=title==""?(UIElement)Icon(icon):LabelIcon(icon,title);b.Padding=Gap(6);b.ToolTip=tip;return b;
 }
 void Manager(){
  if(!Leave())return;ShutdownProject();current=saved="";Title="ARQ Editor   —   Project Manager";sample=false;
  root=new DockPanel{Background=Color(bg)};Content=root;Zoom(scale);
  var frame=new DockPanel{Width=880,Height=505,HorizontalAlignment=HorizontalAlignment.Center,VerticalAlignment=VerticalAlignment.Center};
  var headerBar=new DockPanel{Margin=new Thickness(0,0,0,14)};
  Docked(headerBar,Icon("ARQ",33,ink),Dock.Left);Docked(headerBar,Text("    Project Manager",ink,19),Dock.Left);
  var version=Text("Editor   0.1",muted);version.HorizontalAlignment=HorizontalAlignment.Right;headerBar.Children.Add(version);
  Docked(frame,headerBar);
  var body=new DockPanel{LastChildFill=true};
  var filter=Box("");filter.ToolTip="Filter projects";
  var bar=new DockPanel{Margin=new Thickness(0,0,0,6)};
  Docked(bar,Row(ActionIcon("New","Create","New project",Create),ActionIcon("Load","Import","Open a project folder",Pick),
   ActionIcon("PackedScene","Alpine","Open sample scene",()=>Open(null,true))),Dock.Left);
  Docked(bar,Block(Icon("Search"),panel,6),Dock.Left);bar.Children.Add(filter);
  Docked(body,bar);
  var pathBox=Box("");pathBox.ToolTip="Existing ARQ project or empty directory on C";
  var row=new DockPanel{Margin=new Thickness(0,12,0,0)};
  Docked(row,Row(Btn("Open path",()=>Open(Project.Load(pathBox.Text,Engine),false)),Btn("Create at path",()=>Open(Project.Create(pathBox.Text,Engine),false),true)),Dock.Right);
  row.Children.Add(pathBox);Docked(body,row,Dock.Bottom);
  var list=new StackPanel();
  Action populate=()=>{
   list.Children.Clear();
   foreach(string path in Recent().Where(f=>f.IndexOf(filter.Text,StringComparison.OrdinalIgnoreCase)>=0)){
    string dir=path,name=Path.GetFileName(dir);
    try{name=Project.Load(dir,Engine).Name;}catch(Exception){name+="   /   check manifest";}
    var b=Btn("",()=>Open(Project.Load(dir,Engine),false));b.Height=67;b.Background=Color(well);
    b.HorizontalContentAlignment=HorizontalAlignment.Left;
    var labels=new StackPanel{Margin=new Thickness(12,0,0,0)};
    labels.Children.Add(Text(name,ink,16));labels.Children.Add(Text(dir,muted,12));b.Content=Row(Icon("Folder",26,gold),labels);list.Children.Add(b);
   }
   if(list.Children.Count==0)list.Children.Add(Block(Text("No matching projects. Import a folder containing project.arq.toml.",muted),well,15));
  };
  filter.TextChanged+=(s,e)=>populate();populate();
  body.Children.Add(Block(Scroll(list),well,4));frame.Children.Add(Block(body,panel,12));root.Children.Add(frame);
 }
}
