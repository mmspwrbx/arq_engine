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
  readonly Dictionary<int,BitmapSource> thumbnails=new Dictionary<int,BitmapSource>();
  StackPanel Group(string title){
   var p=new StackPanel{Margin=Gap(5)};
   var expander=new Expander{Header=Text(title,ink),Content=p,Foreground=Color(ink),IsExpanded=!folded.Contains(title),Padding=Gap(4)};
   expander.Expanded+=(s,a)=>folded.Remove(title);expander.Collapsed+=(s,a)=>folded.Add(title);
   inspector.Children.Add(Block(expander,well,2));return p;
  }
  static string Hex(double[] c){return "#"+String.Join("",c.Select(v=>((int)Math.Round(Math.Min(1,Math.Max(0,v))*255)).ToString("X2")));}
  void Channels(StackPanel rows,string title,double[] values,bool picker,int count=3){
   if(picker){
    var button=Btn("",()=>{
     using(var dialog=new Forms.ColorDialog{Color=System.Drawing.ColorTranslator.FromHtml(Hex(values)),FullOpen=true}){
      if(dialog.ShowDialog()!=Forms.DialogResult.OK)return;
      var c=dialog.Color;
      Change(()=>{values[0]=c.R/255.0;values[1]=c.G/255.0;values[2]=c.B/255.0;});
     }
    });
    button.Width=80;button.Background=Color(Hex(values));button.ToolTip="Color picker    "+Hex(values);
    rows.Children.Add(Row(button,Text("   "+title+"   "+Hex(values),muted,13)));
   }else rows.Children.Add(Text(title,muted));
   for(int i=0;i<count;i++){
    int j=i;Number(rows,count==1?"Value":(picker?"RGB":"XYZ")[i].ToString(),values[i],picker?0:-20,picker?1:20,v=>values[j]=v);
   }
  }
  void Number(StackPanel stack,string label,double value,double low,double high,Action<double> set){
   var row=Columns(86,-1,76);row.Margin=new Thickness(0,4,0,1);
   var field=Box(value.ToString("0.####",CultureInfo.InvariantCulture));var slider=new Slider{Template=rail,IsMoveToPointEnabled=true,Height=20,Minimum=low,Maximum=high,Value=value,VerticalAlignment=VerticalAlignment.Center,Margin=Gap(4)};
   Cell(row,Text(label,muted,13),0);Cell(row,slider,1);Cell(row,field,2);
   string start=null;bool editing=false;
   slider.ValueChanged+=(s,e)=>{
    if(editing)return;if(start==null)start=doc.Encode();
    double next=Math.Round(slider.Value,4);set(next);field.Text=next.ToString("0.####");Queue(180);
   };
   Action finish=()=>{if(start!=null){Record(start);start=null;Refresh();}};
   slider.PreviewMouseLeftButtonUp+=(s,e)=>finish();slider.LostKeyboardFocus+=(s,e)=>finish();slider.KeyUp+=(s,e)=>finish();
   Action apply=()=>{
    double n;
    if(!double.TryParse(field.Text.Replace(',','.'),NumberStyles.Float,CultureInfo.InvariantCulture,out n)||!(n>=low&&n<=high)){field.Text=slider.Value.ToString("0.####");return;}
    if(Math.Abs(n-slider.Value)<.00001)return;
    editing=true;slider.Value=n;editing=false;Change(()=>set(n),false);DrawGraph();
   };
   owner.WheelNumber(field,(decimal)low,(decimal)high,.01m,"0.####",apply);
   field.KeyDown+=(s,e)=>{if(e.Key==Key.Enter){apply();Refresh();}};
   field.LostKeyboardFocus+=(s,e)=>{if(field.IsLoaded)apply();};
   stack.Children.Add(row);
  }
  BitmapSource Thumbnail(int id){
   BitmapSource result;
   if(!thumbnails.TryGetValue(id,out result))thumbnails[id]=result=compiler.Archive.Thumbnail(id);
   return result;
  }
  void Inspect(){
   inspector.Children.Clear();
   var e=compiler.Entry;
   AssignmentPanel();
   var n=doc.Nodes.FirstOrDefault(x=>x.Id==selectedNode);
   if(n!=null&&definition==null){
    var details=Group("Node   /   "+n.Kind);
    if(n.Kind=="Float"||n.Kind=="Color"||n.Kind=="Vector")Channels(details,n.Kind,n.V,n.Kind=="Color",n.Kind=="Float"?1:3);
    if(n.Kind=="Texture Sample"){
     var list=Menu();foreach(var pair in compiler.Tex)MenuItem(list,pair.Value,()=>Change(()=>n.Binding=pair.Key));
     details.Children.Add(Drop(compiler.Tex.ContainsKey(n.Binding)?compiler.Tex[n.Binding]:"Pick sampler",list));
    }
    details.Children.Add(Text("Right-click a socket to unlink",muted,12));
    if(n.Kind!="Material Output")details.Children.Add(Btn("Delete node",()=>DeleteNode(n.Id)));
   }
   var surface=Group("Surface");
   surface.Children.Add(Text(compiler.Archive.Slots[doc.Slot].Name+"    →    "+e.Stage+".f.glsl",mint,13));
   surface.Children.Add(Row(Btn("Fragment",()=>Page(1)),Btn("Vertex",()=>Page(2)),Btn("Revert code",()=>{if(definition==null)Change(()=>doc.Draft="");})));
   Channels(surface,e.Label,doc.Color,true);
   Number(surface,e.Scalar,doc.Scalar,0,2,v=>doc.Scalar=v);
   surface.Children.Add(Btn("Reset surface",()=>Change(()=>{doc.Color=compiler.Default().Color;doc.Scalar=e.Default;})));
   var light=Group("Lighting & atmosphere");
   Number(light,"Direct ×",doc.Sun,0,2,v=>doc.Sun=v);
   Number(light,"Fog +",doc.Haze,0,1,v=>doc.Haze=v);
   Number(light,"Backdrop",doc.Background,0,1,v=>doc.Background=v);
   light.Children.Add(Row(Btn("Daylight",()=>Change(()=>{doc.Sun=1;doc.Haze=0;})),Btn("Diffuse",()=>Change(()=>{doc.Sun=.28;doc.Haze=.26;}))));
   light.Children.Add(Row(Btn("Dark",()=>Change(()=>doc.Background=.025)),Btn("Gray",()=>Change(()=>doc.Background=.35)),Btn("Light",()=>Change(()=>doc.Background=.85))));
   var looks=Menu();
   foreach(string f in Directory.GetFiles(MaterialRoot(owner.project)).Where(x=>x.EndsWith(".arqlook")||x.EndsWith(".arqmat"))){
    try{var preset=owner.ReadLook(f);if(preset.Slot!=doc.Slot)continue;compiler.Validate(preset);
     MenuItem(looks,Path.GetFileName(f),()=>Set(preset));
    }catch(Exception ex){owner.Notify(ex.Message);}
   }
   MenuItem(looks,"Packed defaults",()=>Set(compiler.Default()));light.Children.Add(Drop("Load into current A/B slot   ▾",looks));
   var textures=Group("Textures");
   var archive=compiler.Archive;var slot=archive.Slots[doc.Slot];
   foreach(var pair in compiler.AllMaps){
    int j=pair.Key;string key=j.ToString();bool edit=compiler.Tex.ContainsKey(j);
    int id=edit?doc.Maps[key]:slot.Maps[j-3];
    string label="b"+j+"    "+pair.Value;
    if(id>=archive.Images.Count||(e.Locked??new int[0]).Contains(j)){textures.Children.Add(Text(label+"   /   runtime",muted,13));continue;}
    var info=archive.Images[id];var pic=new Image{Width=58,Height=54,Source=Thumbnail(id),ToolTip=new Image{Source=Thumbnail(id),MaxWidth=320,MaxHeight=320}};
    var text=new StackPanel();text.Children.Add(Text(label,ink,13));
    string caption="#"+id+"   "+info.W+" × "+info.H;
    if(edit){
     var list=Menu();
     for(int k=0;k<archive.Images.Count;k++){
      int at=k;var t=archive.Images[k];if(t.Layers!=1||t.Format!=5)continue;
      var item=new MenuItem{Header=Row(new Image{Width=42,Height=36,Source=Thumbnail(k)},Text("    #"+k+"   "+t.W+" × "+t.H)),Background=Color(panel),Foreground=Color(ink)};
      item.Click+=(s,a)=>Change(()=>doc.Maps[key]=at);list.Items.Add(item);
     }
     text.Children.Add(Drop(caption+"   ▾",list));
    }else text.Children.Add(Text(caption+" × "+info.Layers,muted,12));
    textures.Children.Add(Block(Row(pic,text),well,3));
   }
   textures.Children.Add(Btn("Reset texture links",()=>Change(()=>doc.Maps=compiler.Default().Maps)));
   var raw=Group("Packed block");
   raw.Children.Add(Text("2048 bytes   /   float view, read only",gold,13));
   var data=Text(archive.Fields(doc.Slot,Path.Combine(owner.project.Assets,"layouts.json")),muted,12);
   data.TextWrapping=TextWrapping.Wrap;raw.Children.Add(data);
  }
 }
}

partial class Studio {
 sealed partial class Bench {
  readonly ControlTemplate rail=(ControlTemplate)System.Windows.Markup.XamlReader.Parse(
   @"<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='Slider'>
    <Grid Background='Transparent'>
     <Border VerticalAlignment='Center' Height='5' CornerRadius='2' Background='#15181E'/>
     <Track x:Name='PART_Track' VerticalAlignment='Center' Height='16'>
      <Track.DecreaseRepeatButton><RepeatButton Command='Slider.DecreaseLarge'>
       <RepeatButton.Template><ControlTemplate><Border Height='5' CornerRadius='2' Background='#527EAC'/></ControlTemplate></RepeatButton.Template>
      </RepeatButton></Track.DecreaseRepeatButton>
      <Track.Thumb><Thumb Width='10'><Thumb.Template><ControlTemplate><Border Background='#70BAFA' CornerRadius='3' Height='14'/></ControlTemplate></Thumb.Template></Thumb></Track.Thumb>
      <Track.IncreaseRepeatButton><RepeatButton Command='Slider.IncreaseLarge'>
       <RepeatButton.Template><ControlTemplate><Border Background='Transparent'/></ControlTemplate></RepeatButton.Template>
      </RepeatButton></Track.IncreaseRepeatButton>
     </Track>
    </Grid></ControlTemplate>");
 }
}
