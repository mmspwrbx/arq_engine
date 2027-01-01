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
 sealed partial class Bench {
  readonly DockPanel graphPanel=new DockPanel();
  readonly Canvas board=new Canvas{ClipToBounds=true,Background=Color(bg),Focusable=true};
  readonly Canvas plane=new Canvas();
  readonly TextBox searchNode=Box("");
  double zoom=.78,panX=18,panY=15;
  int moving,link;
  bool panning,fromOutput;
  int pin;
  Point origin,dragStart,cursor;
  string previous;
  const double nodeWidth=192;
  static string Socket(char t){return t=='f'?"#B3BAC9":t=='u'?"#76D7BD":"#F5C974";}
  static string TypeName(char t){return t=='f'?"Float":t=='u'?"UV":"Vec3";}
  static Point Port(MatNode n,int index){
   return index<0?new Point(n.X+nodeWidth,n.Y+47):new Point(n.X,n.Y+47+23*index);
  }
  Point GraphPoint(Point p){return new Point((p.X-panX)/zoom,(p.Y-panY)/zoom);}
  void TransformGraph(){plane.RenderTransform=new MatrixTransform(zoom,0,0,zoom,panX,panY);}
  void Fit(){
   if(board.ActualWidth<30||board.ActualHeight<30)return;
   double x=doc.Nodes.Min(n=>n.X),y=doc.Nodes.Min(n=>n.Y);
   double w=doc.Nodes.Max(n=>n.X)+nodeWidth-x,h=doc.Nodes.Max(n=>n.Y+70+Math.Max(0,n.Pins.Length-1)*23)-y;
   zoom=Math.Max(.22,Math.Min(1.2,Math.Min((board.ActualWidth-48)/w,(board.ActualHeight-38)/h)));
   panX=(board.ActualWidth-zoom*w)*.5-x*zoom;panY=(board.ActualHeight-zoom*h)*.5-y*zoom;TransformGraph();
  }
  void InitGraph(){
   searchNode.Width=125;searchNode.ToolTip="Search nodes and press Enter";
   searchNode.KeyDown+=(s,a)=>{if(a.Key==Key.Enter)Picker();};
   var bar=Row(searchNode,Btn("+ Add",Picker,true),Btn("Frame all",Fit),Text("   MMB pan   ·   Wheel zoom   ·   RMB unlink",muted,12));
   Docked(graphPanel,Block(bar,well,3));
   graphPanel.Children.Add(board);board.Children.Add(plane);
   board.Loaded+=(s,a)=>Fit();
   board.MouseWheel+=(s,a)=>{
    var p=a.GetPosition(board);var anchor=GraphPoint(p);
    zoom=Math.Max(.2,Math.Min(2.4,zoom*Math.Pow(1.16,a.Delta/120.0)));
    panX=p.X-zoom*anchor.X;panY=p.Y-zoom*anchor.Y;TransformGraph();a.Handled=true;
   };
   board.MouseDown+=(s,a)=>{
    if(a.ChangedButton==MouseButton.Middle||a.ChangedButton==MouseButton.Left){
     if(a.ChangedButton==MouseButton.Left){selectedNode=0;Inspect();DrawGraph();}
     origin=a.GetPosition(board);panning=true;board.CaptureMouse();board.Focus();
    }else if(a.ChangedButton==MouseButton.Right)Picker();
   };
   board.MouseMove+=(s,a)=>{
    Point p=a.GetPosition(board);cursor=GraphPoint(p);
    if(panning){panX+=p.X-origin.X;panY+=p.Y-origin.Y;origin=p;TransformGraph();}
    else if(moving!=0){
     var n=doc.Nodes.Single(k=>k.Id==moving);
     n.X=dragStart.X+(p.X-origin.X)/zoom;n.Y=dragStart.Y+(p.Y-origin.Y)/zoom;DrawGraph();
    }else if(link!=0)DrawGraph();
   };
   board.MouseUp+=(s,a)=>{
    cursor=GraphPoint(a.GetPosition(board));
    if(link!=0)Connect();
    else if(moving!=0){if(lastGood==previous)lastGood=doc.Encode();Record(previous);}
    moving=link=0;panning=false;board.ReleaseMouseCapture();DrawGraph();
   };
   board.LostMouseCapture+=(s,a)=>{if(moving!=0)Record(previous);moving=link=0;panning=false;DrawGraph();};
   board.KeyDown+=(s,a)=>{
    if(a.Key==Key.Delete&&selectedNode!=0)DeleteNode(selectedNode);
    if(a.Key==Key.A&&Keyboard.Modifiers==ModifierKeys.Shift){searchNode.Focus();searchNode.SelectAll();}
    if(a.Key==Key.Home)Fit();
   };
  }
  public void Terrain(){
   Change(()=>{
    doc.Nodes.Clear();
    var h=Wires.Add(doc,"Height",0,205);var s=Wires.Add(doc,"Slope",0,305);
    var f=Wires.Add(doc,"Relief",214,220);f.Pins=new[]{h.Id,s.Id};
    var a=Wires.Add(doc,"Color",214,0);a.V=new[]{1.0,.76,.55};
    var b=Wires.Add(doc,"Color",214,104);b.V=new[]{.42,.78,.96};
    var tint=Wires.Add(doc,"Mix",432,93);tint.Pins=new[]{a.Id,b.Id,f.Id};
    var src=Wires.Add(doc,"Surface",432,0);
    var mul=Wires.Add(doc,"Multiply",655,44);mul.Pins=new[]{src.Id,tint.Id};
    Wires.Add(doc,"Material Output",870,45).Pins[0]=mul.Id;
   });
  }
  void Picker(){
   if(definition!=null){message.Text="Open the parent definition to edit this graph";return;}
   var list=Menu();list.PlacementTarget=searchNode;
   foreach(string kind in Wires.Types.Keys.Where(x=>x.IndexOf(searchNode.Text,StringComparison.OrdinalIgnoreCase)>=0&&x!="Material Output")){
    MenuItem(list,kind,()=>{
     var p=GraphPoint(new Point(board.ActualWidth/2,board.ActualHeight/2));
     Change(()=>{
      var n=Wires.Add(doc,kind,p.X-90,p.Y-32);
      while(doc.Nodes.Any(k=>k!=n&&Math.Abs(k.X-n.X)<16&&Math.Abs(k.Y-n.Y)<16)){n.X+=23;n.Y+=30;}
      if(n.Kind=="Texture Sample")n.Binding=compiler.Tex.Keys.FirstOrDefault();
      selectedNode=n.Id;
     });
     searchNode.Clear();
    });
   }
   if(list.Items.Count==0){message.Text="No matching nodes. The graph already has one Material Output.";return;}
   list.IsOpen=true;
  }
  void DeleteNode(int id){
   if(doc.Nodes.Any(n=>n.Id==id&&n.Kind=="Material Output")){message.Text="One Material Output is required.";return;}
   Change(()=>{doc.Nodes.RemoveAll(n=>n.Id==id);foreach(var n in doc.Nodes)for(int j=0;j<n.Pins.Length;j++)if(n.Pins[j]==id)n.Pins[j]=0;selectedNode=0;});
  }
  void Connect(){
   foreach(var target in doc.Nodes.ToArray()){
    if(fromOutput){
     for(int i=0;i<target.Pins.Length;i++)if((Port(target,i)-cursor).Length<17){
      int j=i;Change(()=>target.Pins[j]=link);return;
     }
    }else if(target.Kind!="Material Output"&&(Port(target,-1)-cursor).Length<17){
     Change(()=>doc.Nodes.Single(k=>k.Id==link).Pins[pin]=target.Id);return;
    }
   }
  }
  void Place(FrameworkElement element,double x,double y){
   Canvas.SetLeft(element,x);Canvas.SetTop(element,y);plane.Children.Add(element);
  }
  void Cable(Point a,Point b,char type){
   double d=Math.Max(45,Math.Abs(b.X-a.X)*.45);
   var fig=new PathFigure{StartPoint=a};fig.Segments.Add(new BezierSegment(new Point(a.X+d,a.Y),new Point(b.X-d,b.Y),b,true));
   plane.Children.Add(new System.Windows.Shapes.Path{Data=new PathGeometry(new[]{fig}),Stroke=Color(Socket(type)),StrokeThickness=2.8,IsHitTestVisible=false});
  }
  void Handle(MatNode n,int i,char type){
   Point p=Port(n,i);
   var dot=new System.Windows.Shapes.Ellipse{Width=17,Height=17,Fill=Color(Socket(type)),Stroke=Color(edge),StrokeThickness=2,Cursor=Cursors.Cross,ToolTip=TypeName(type)+"   /   Drag to connect, right-click to remove"};
   dot.MouseDown+=(s,a)=>{
    if(a.ChangedButton==MouseButton.Middle)return;
    a.Handled=true;
    if(a.ChangedButton==MouseButton.Right){
     Change(()=>{if(i>=0)n.Pins[i]=0;else foreach(var t in doc.Nodes)for(int k=0;k<t.Pins.Length;k++)if(t.Pins[k]==n.Id)t.Pins[k]=0;});return;
    }
    link=n.Id;pin=i;fromOutput=i<0;cursor=p;board.CaptureMouse();
   };
   Place(dot,p.X-8.5,p.Y-8.5);
  }
  void DrawGraph(){
   plane.Children.Clear();TransformGraph();
   foreach(var n in doc.Nodes){
    for(int k=0;k<n.Pins.Length;k++)if(n.Pins[k]!=0){
     var src=doc.Nodes.Single(x=>x.Id==n.Pins[k]);Cable(Port(src,-1),Port(n,k),Wires.Types[n.Kind][k+1]);
    }
   }
   var linked=doc.Nodes.FirstOrDefault(n=>n.Id==link);
   if(linked!=null){var p=Port(linked,pin);Cable(fromOutput?p:cursor,fromOutput?cursor:p,Wires.Types[linked.Kind][pin+1]);}
   foreach(var n in doc.Nodes){
    string sig=Wires.Types[n.Kind];var stack=new StackPanel();
    stack.Children.Add(Block(Text(n.Kind+"    #"+n.Id,n.Id==selectedNode?gold:ink,15),n.Id==selectedNode?hot:panel,6));
    var body=new Grid{Height=35+23*Math.Max(0,n.Pins.Length-1),Margin=new Thickness(14,0,14,0)};
    for(int k=0;k<n.Pins.Length;k++){
     string label=TypeName(sig[k+1]);if(n.Pins.Length>1)label=(n.Kind=="Color Ramp"?new[]{"T","Low","High"}:n.Kind=="Relief"?new[]{"Height","Slope"}:new[]{"A","B","Fac"})[k]+" · "+label;
     body.Children.Add(new TextBlock{Text=label,Foreground=Color(Socket(sig[k+1])),FontSize=13,VerticalAlignment=VerticalAlignment.Top,Margin=new Thickness(0,5+23*k,0,0)});
    }
    if(sig[0]!='-')body.Children.Add(new TextBlock{Text=TypeName(sig[0]),HorizontalAlignment=HorizontalAlignment.Right,VerticalAlignment=VerticalAlignment.Top,Foreground=Color(Socket(sig[0])),Margin=new Thickness(0,5,0,0)});
    if(n.Kind=="Color")body.Children.Add(new Border{Background=Color(Hex(n.V)),Width=90,Height=17,HorizontalAlignment=HorizontalAlignment.Left});
    if(n.Kind=="Float"||n.Kind=="Vector")body.Children.Add(Text(String.Join(" ",n.V.Take(n.Kind=="Float"?1:3).Select(x=>x.ToString("0.##"))),ink,12));
    stack.Children.Add(body);
    var card=new Border{Child=stack,Width=nodeWidth,Background=Color(well),BorderThickness=Gap(2),BorderBrush=Color(n.Id==selectedNode?gold:edge),CornerRadius=new CornerRadius(5),Cursor=Cursors.SizeAll};
    card.MouseLeftButtonDown+=(s,a)=>{
     a.Handled=true;selectedNode=moving=n.Id;previous=doc.Encode();origin=a.GetPosition(board);dragStart=new Point(n.X,n.Y);
     board.Focus();board.CaptureMouse();Inspect();DrawGraph();
    };
    Place(card,n.X,n.Y);
    for(int k=0;k<n.Pins.Length;k++)Handle(n,k,sig[k+1]);
    if(sig[0]!='-')Handle(n,-1,sig[0]);
   }
  }
 }
}
