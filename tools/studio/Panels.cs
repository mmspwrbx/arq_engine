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

partial class Studio {
 TextBox[] worldInputs;bool detailsBusy;
 static readonly string[] meshNames={"Cabin","Pine","Granite","Signpost","Crate","Beacon"};
 void SpawnProp(int j){if(!playing&&!placement)Send(preview,"spawn\t"+j);}
 void RefreshTree(){
  if(hierarchy==null||header==null)return;hierarchy.Children.Clear();
  string filter=search.Text;var world=header[5].StartsWith("1 ");
  if((world||sample)&&(world?"Procedural World":"Alpine").IndexOf(filter,StringComparison.OrdinalIgnoreCase)>=0)TreeRow(world?"Procedural World":"Alpine", "0",true);
  if(location!=null){var b=ActionIcon("WorldEnvironment","Location Prefab","Edit placement rules",()=>{if(!placement)Cmd("select\t0");});b.Background=Color(selected=="0"||placement?hot:well);b.HorizontalContentAlignment=HorizontalAlignment.Left;hierarchy.Children.Add(b);if(placement)return;}
  foreach(var group in objects.Where(o=>(o[2]+" "+o[3]+" "+o[0]).IndexOf(filter,StringComparison.OrdinalIgnoreCase)>=0).GroupBy(o=>o[2])){
   hierarchy.Children.Add(Block(Text("  ▾  "+group.Key+"   "+group.Count(),muted),panel,5));
   foreach(var row in group)TreeRow((row[1]=="0"?"":"     ")+row[3],row[0],false);
  }
  if(location==null&&!world&&!sample&&objects.Length==0)hierarchy.Children.Add(Block(Text("Empty scene    /    + Add",muted),panel,9));
 }
 void TreeRow(string text,string id,bool world){
  var b=ActionIcon(world?"WorldEnvironment":"Node3D",text,"Select "+text,()=>Cmd("select\t"+id));b.Background=Color(selected==id?hot:well);b.HorizontalContentAlignment=HorizontalAlignment.Left;
  var m=Menu();if(!world){
   MenuItem(m,"Duplicate",()=>Cmd("duplicate"));MenuItem(m,"Focus",()=>Send(preview,"focus"));MenuItem(m,"Create prefab",Prefab);MenuItem(m,"Delete",()=>Cmd("delete"));
  }else if(!sample)MenuItem(m,"Remove World",()=>Cmd("world\t"+header[2]+"\t100\t0\t100\t3650\t0\t120\t104\t0"));
  b.PreviewMouseRightButtonDown+=(s,e)=>Cmd("select\t"+id);if(m.Items.Count>0)b.ContextMenu=m;hierarchy.Children.Add(b);
 }
 void Prefab(){var f=Path.Combine(Path.GetDirectoryName(scenePath),"Object_"+selected+".prefab");if(File.Exists(f)&&MessageBox.Show("Replace this prefab?","ARQ",MessageBoxButton.OKCancel)!=MessageBoxResult.OK)return;Cmd("prefab\t"+f);}
 StackPanel section;readonly HashSet<string> folded=new HashSet<string>();
 void Heading(string s){
  section=new StackPanel{Margin=Gap(3)};
  var group=new Expander{Header=Text(s),Background=Color(well),Foreground=Color(ink),IsExpanded=!folded.Contains(s),Content=section,Margin=new Thickness(0,3,0,3),Padding=Gap(3)};
  group.Expanded+=(o,e)=>folded.Remove(s);group.Collapsed+=(o,e)=>folded.Add(s);inspector.Children.Add(group);
 }
 string biome,weather;
 void Choice(string key,string value,string[] options,Action<string> apply){
  var g=Columns(99,-1);g.Margin=Gap(2);Cell(g,Text(key,muted),0);var m=Menu();var b=Drop(options[int.Parse(value)]+"   ▾",m);b.HorizontalContentAlignment=HorizontalAlignment.Left;
  for(int n=0;n<options.Length;n++){int i=n;MenuItem(m,options[i],()=>{apply(i.ToString());b.Content=options[i]+"   ▾";});}
  Cell(g,b,1);section.Children.Add(g);
 }
 TextBox Entry(string key,string value,Action<string> apply=null){
  var g=Columns(99,-1);g.Margin=new Thickness(0,3,0,3);Cell(g,Text(key,muted),0);
  var field=Box(value);Cell(g,field,1);section.Children.Add(g);
  if(apply!=null){field.KeyDown+=(s,e)=>{if(e.Key==Key.Enter){apply(field.Text);e.Handled=true;}};field.LostKeyboardFocus+=(s,e)=>{if(!detailsBusy&&field.Text!=value)apply(field.Text);};}
  return field;
 }
 // Keep partial deltas from high-resolution wheels local to the focused field.
 void WheelNumber(TextBox field,decimal min,decimal max,decimal step,string format,Action changed=null){
  int remainder=0;
  field.ToolTip=(field.ToolTip==null?"":field.ToolTip+"   ·   ")+"Click, then scroll to adjust   ·   Shift ×10   ·   Enter to apply";
  field.LostKeyboardFocus+=(s,e)=>remainder=0;
  field.PreviewMouseWheel+=(s,e)=>{
   if(!field.IsKeyboardFocusWithin||!field.IsMouseOver||field.IsReadOnly||playing)return;
   e.Handled=true;
   int delta=remainder+e.Delta;
   int ticks=delta/120;remainder=delta%120;
   decimal value;
   if(ticks==0||!decimal.TryParse(field.Text.Replace(',','.'),NumberStyles.Float,CultureInfo.InvariantCulture,out value))return;
   value=Math.Max(min,Math.Min(max,value));
   decimal amount=step*ticks*(Keyboard.Modifiers.HasFlag(ModifierKeys.Shift)?10:1);
   string next=Math.Max(min,Math.Min(max,value+amount)).ToString(format,CultureInfo.InvariantCulture);
   if(next==field.Text)return;
   field.Text=next;field.SelectAll();
   if(changed!=null)changed();
  };
 }
 TextBox WorldNumber(string key,string text,decimal min,decimal max,decimal step=1,bool sky=false){
  var field=Entry(key,text);
  WheelNumber(field,min,max,step,step==0.1m?"0.0":"0",sky?(Action)PreviewAtmosphere:null);
  field.KeyDown+=(s,e)=>{if(e.Key==Key.Enter){e.Handled=true;ApplyWorld();}};
  return field;
 }
 bool skyDraft;
 void PreviewAtmosphere(){
  // Preview only the clock and calendar. Generation stays staged until Apply.
  decimal hour;int day;
  if(!decimal.TryParse(worldInputs[5].Text,NumberStyles.Float,CultureInfo.InvariantCulture,out hour)
    ||hour<0||hour>23.9m||!int.TryParse(worldInputs[6].Text,out day)||day<0||day>365)return;
  var draft=(string[])header.Clone();
  var settings=draft[5].Split(' ');
  settings[4]=Math.Round(hour*10).ToString(CultureInfo.InvariantCulture);
  settings[5]=day.ToString(CultureInfo.InvariantCulture);
  draft[5]=String.Join(" ",settings);
  int end=current.IndexOf('\x1e');
  if(end<0)return;
  Send(preview,"state\t"+selected+"\t"+String.Join("\t",draft)+current.Substring(end));
  skyDraft=true;
 }
 void RefreshDetails(){
  if(header==null)return;detailsBusy=true;RefreshTree();inspector.Children.Clear();section=inspector;inspector.IsEnabled=!playing;
  if(skyDraft){skyDraft=false;Send(preview,"state\t"+selected+"\t"+current);}
  var o=objects.FirstOrDefault(a=>a[0]==selected);
  if(location!=null&&(o==null||placement))LocationInspector();
  else if(o==null){
   if(header[5].StartsWith("1 ")){
    section.Children.Add(LabelIcon("WorldEnvironment","Procedural World"));
    var val=header[5].Split(' ');biome=val[3];weather=val[6];worldInputs=new TextBox[8];
    Heading("Generation");
    worldInputs[0]=WorldNumber("Seed",header[2],-9999999,9999999);
    worldInputs[1]=WorldNumber("Relief %",header[3],0,150);
    worldInputs[2]=WorldNumber("Density %",val[1],0,100);
    worldInputs[3]=WorldNumber("Range (m)",val[2],1000,3650,10);
    Choice("Biome",biome,new[]{"Automatic","Golden grassland","Green woodland","Alpine"},v=>biome=v);
    Geography();
    Heading("Atmosphere");
    worldInputs[5]=WorldNumber("Hour",(int.Parse(val[4])/10.0).ToString("0.0"),0,23.9m,0.1m,true);
    worldInputs[6]=WorldNumber("Day of year",val[5],0,365,1,true);
    Choice("Weather",weather,new[]{"Clear","Cloudy","Overcast","Mist","Fair","Wind","Drizzle","Rain","Shower","Storm","Hail","Sleet","Snow","Blizzard","Sunshower"},v=>weather=v);
    Heading("Season");section.Children.Add(new WrapPanel{Children={Season("Spring",104),Season("Summer",192),Season("Autumn",283),Season("Winter",348)}});
    section=inspector;section.Children.Add(Btn("Apply world settings",ApplyWorld,true));Hint("Scroll a focused number to adjust it. Time and day preview live. Press Enter or Apply to commit.");
   }else if(!sample){Heading("SCENE");Hint("Select a mesh or add a world.");section.Children.Add(Btn("+   Procedural World",AddWorld,true));}
   else Hint("Alpine   /   Phase 3 sample");
  }else{
   Heading("Entity     #"+selected);Entry("Name",o[3],a=>Cmd("name\t"+a));Entry("Group",o[2],a=>Cmd("group\t"+a));Entry("Parent",o[1],a=>Cmd("parent\t"+a));
   Heading("Transform");string[] keys={"Position","Rotation","Scale","Tint","Spin °/s"};
   decimal[] minima={-500,-3600,0.05m,0,-360},maxima={500,3600,15,2,360},steps={0.025m,0.65m,0.01m,0.01m,1};
   for(int n=0;n<5;n++){
    int j=n;var values=o[5+n].Split(' ');
    if(n>=3)section.Children.Add(Btn((values[0]=="-"?"+  ":"Remove   ")+keys[n],()=>Cmd("toggle\t"+j)));
    if(values[0]=="-")continue;
    var row=Columns(-1,-1,-1);section.Children.Add(Block(Text(keys[n],muted),panel,4));
    for(int k=0;k<values.Length;k++){
     int axis=k;string old=values[k];var box=Box(old);box.ToolTip="XYZ"[k].ToString();
     WheelNumber(box,minima[j],maxima[j],steps[j],"0.#######");
     box.Foreground=Color(new[]{"#FFA190","#A4DBAD","#94C4FF"}[k]);Cell(row,box,k);
     Action apply=()=>{if(!detailsBusy&&box.Text!=old){old=box.Text;Cmd("field\t"+j+"\t"+axis+"\t"+old);}};
     box.KeyDown+=(s,e)=>{if(e.Key==Key.Enter)apply();};box.LostKeyboardFocus+=(s,e)=>apply();
    }section.Children.Add(row);
   }
   Hint("Mesh   /   "+o[4]);section.Children.Add(Row(Btn("Duplicate",()=>Cmd("duplicate")),Btn("Delete",()=>Cmd("delete"))));section.Children.Add(Btn("Create prefab",Prefab,true));
  }
  detailsBusy=false;
 }
 void Hint(string text){var t=Text(text,muted,12);t.TextWrapping=TextWrapping.Wrap;t.Margin=Gap(7);section.Children.Add(t);}
 Button Season(string name,int day){return Btn(name,()=>{worldInputs[6].Text=day.ToString();ApplyWorld();});}
 TextBox[] bands;
 string bandFile;
 readonly int[] bandMin={1,-50000,300,-100,0,0},bandMax={2,50000,50000,100,100,100};
 void Geography(){
  bands=null;
  if(provider==null)return;
  bandFile=Path.Combine(provider.Assets,"world.climate");
  if(!File.Exists(bandFile))return;
  var values=File.ReadAllText(bandFile).Trim().Split(new[]{' ','\r','\n','\t'},StringSplitOptions.RemoveEmptyEntries);
  Heading("Climate gradient");
  if(values.Length!=6){Hint("Invalid world.climate preset");return;}
  string[] names={"Generation (1 = legacy)","South starts at Z","Transition (m)","Humidity offset %","Southern flora %","Landmarks %"};
  bands=new TextBox[6];
  for(int i=0;i<6;i++)bands[i]=WorldNumber(names[i],values[i],bandMin[i],bandMax[i]);
  Hint("Apply updates the project climate preset for new worlds. Saved journeys keep their original climate.");
  section.Children.Add(Btn("Survey applied climate",SurveyClimate));
 }
 async void SurveyClimate(){
  int seed;
  if(provider==null||!int.TryParse(worldInputs[0].Text,out seed)){Notify("Invalid seed");return;}
  try{
   var start=Setup(provider.Binary(provider.Preview),"--climate "+seed,StateDir,StateDir);
   start.EnvironmentVariables["ARQ_STUDIO_ASSETS"]=provider.Assets;
   using(var p=Process.Start(start)){
    var errors=p.StandardError.ReadToEndAsync();
    var lines=await p.StandardOutput.ReadToEndAsync();
    var error=await errors;
    if(lines.Length==0){Notify("Rebuild the world adapter. "+error);return;}
    var text=new TextBox{Text=lines,IsReadOnly=true,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Auto,FontFamily=new FontFamily("Consolas"),Padding=new Thickness(10)};
    new Window{Title="Climate and watershed sites / "+seed,Width=860,Height=580,Content=text}.Show();
   }
  }catch(Exception e){Notify(e.Message);}
 }
 bool SaveClimate(){
  if(bands==null)return true;
  int[] values=new int[bands.Length];
  for(int i=0;i<values.Length;i++){
   if(!int.TryParse(bands[i].Text,out values[i])||values[i]<bandMin[i]||values[i]>bandMax[i]){
    Notify("Climate value out of range");bands[i].Focus();return false;
   }
  }
  var next=String.Join(" ",values);
  try{
   if(File.ReadAllText(bandFile).Trim()!=next){
    File.WriteAllText(bandFile,next+"\n",Utf);
    StartPreview(true);
   }
   return true;
  }catch(IOException e){Notify(e.Message);return false;}
   catch(UnauthorizedAccessException e){Notify(e.Message);return false;}
 }
 void ApplyWorld(){
  var v=worldInputs.Select(b=>b==null?"":b.Text).ToArray();v[4]=biome;v[7]=weather;double hour;
  if(!double.TryParse(v[5],out hour)){Notify("Invalid hour");return;}v[5]=Math.Round(hour*10).ToString();
  if(!SaveClimate())return;
  Cmd("world\t"+v[0]+"\t"+v[1]+"\t1\t"+String.Join("\t",v.Skip(2)));
 }
}
