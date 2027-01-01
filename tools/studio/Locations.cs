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
// Packed-scene workflow: one resource tab, local child transforms, transient instances.
partial class Studio{
 Page location;
 bool placement;
 Process survey;
 string placementSeed="1070",pose,draft;
 readonly List<string[]> candidates=new List<string[]>();
 string LocationFolder {get{return Project.Local(project.Root,Path.Combine(project.Assets,"locations"));}}
 static bool IsLocation(string f){return f.EndsWith(".location",StringComparison.OrdinalIgnoreCase);}
 static bool ChangedRules(Page p){return p.Rules!=null&&String.Join(" ",p.Rules)!=p.SavedRules;}
 void PickLocation(bool create){
  if(sample||playing)return;
  string folder=LocationFolder;
  if(create)Directory.CreateDirectory(folder);
  Microsoft.Win32.FileDialog dlg=create?(Microsoft.Win32.FileDialog)new Microsoft.Win32.SaveFileDialog():new Microsoft.Win32.OpenFileDialog();
  dlg.Filter="Location Prefab|*.location";dlg.DefaultExt=".location";dlg.InitialDirectory=folder;
  if(dlg.ShowDialog()!=true)return;
  string file=Project.Local(folder,dlg.FileName);
  if(!String.Equals(Path.GetDirectoryName(file),folder,StringComparison.OrdinalIgnoreCase)||!IsLocation(file)||create&&File.Exists(file)){
   Notify("Use a unique .location name directly inside the project's locations folder.");return;
  }
  ActivateScene(file,create);
 }
 static string[] ReadRules(string file,bool create){
  if(create)return ("ARQ-LOCATION 1 "+BitConverter.ToUInt64(Guid.NewGuid().ToByteArray(),0)+" 15 0 100 15 6 5 64 85 48 15 0.4 all").Split(' ');
  if(new FileInfo(file).Length>1048576)throw new IOException("Location exceeds 1 MiB");
  var fields=File.ReadLines(file,Utf).First().Split(new[]{' ','\t'},StringSplitOptions.RemoveEmptyEntries);
  if(fields.Length!=15||fields[0]!="ARQ-LOCATION"||fields[1]!="1")throw new IOException("Unknown location format");
  return fields;
 }
 void SaveLocation(Page page){
  if(placement||page.PendingRules!=null)return;
  page.PendingRules=String.Join(" ",page.Rules);
  Cmd("save_location\t"+page.File+"\t"+page.PendingRules);
 }
 void Rule(int i,string value){
  location.Rules[i]=value;
  location.Dirty=current!=saved||ChangedRules(location);
  DrawTabs();
  if(i==7)Send(preview,"bounds\t"+value);
 }
 void NumberRule(int i,string label,decimal min,decimal max,decimal step=1){
  var field=Entry(label,location.Rules[i]);
  WheelNumber(field,min,max,step,"0.##");
  field.TextChanged+=(s,e)=>Rule(i,field.Text.Replace(',','.'));
 }
 void MaskRule(int i,string[] names){
  var row=Columns(-1,-1);
  int bits=int.Parse(location.Rules[i]);
  for(int j=0;j<names.Length;j++){
   int bit=1<<j;
   if(j%2==0)row.RowDefinitions.Add(new RowDefinition());
   var b=Btn(names[j],()=>{},(bit&bits)!=0);b.Margin=Gap(1);
   b.Click+=(s,e)=>{
    if(bits==bit){Notify("Keep at least one choice enabled.");return;}
    bits^=bit;Rule(i,bits.ToString());
    b.Background=Color((bit&bits)!=0?hot:panel);b.Foreground=Color((bit&bits)!=0?gold:muted);
   };
   Cell(row,b,j%2,j/2);
  }
  section.Children.Add(row);
 }
 void LocationInspector(){
  section.Children.Add(LabelIcon("WorldEnvironment","Location Prefab"));
  Heading("Placement preview");
  var seed=Entry("World seed",placementSeed);
  WheelNumber(seed,0,2000000000,1,"0");
  seed.TextChanged+=(s,e)=>placementSeed=seed.Text;
  seed.KeyDown+=(s,e)=>{if(e.Key==Key.Enter)Survey();};
  var presets=new WrapPanel();
  foreach(string n in new[]{"1070","42","98765"})presets.Children.Add(Btn(n,()=>{seed.Text=n;Survey();}));
  section.Children.Add(presets);
  section.Children.Add(Btn("Preview Placement",Survey,true));
  if(placement){
   section.Children.Add(Btn("Return to Local",ReturnLocal));
   var accepted=candidates.Where(x=>x[1]=="Accepted").ToArray();
   Hint(accepted.Length+" accepted   ·   "+(candidates.Count-accepted.Length)+" rejected     /     Select to focus");
   Heading("Accepted sites");
   foreach(var row in accepted)SiteButton(row);
   Heading("Rejected sites");
   foreach(var group in candidates.Where(x=>x[1]!="Accepted").GroupBy(x=>x[1])){
    var groupPanel=new StackPanel();
    var nested=new Expander{Header=Text(group.Key+"   ("+group.Count()+")",muted),Content=groupPanel,Foreground=Color(ink),Padding=Gap(2)};
    var parent=section;section=groupPanel;
    foreach(var row in group.Take(10))SiteButton(row);
    section=parent;section.Children.Add(nested);
   }
   Hint("Up to 10 examples per reason. Placement preview is read only.");return;
  }
  Heading("Allowed biomes");
  MaskRule(3,new[]{"Forest","Meadow","Field","Alpine"});
  Heading("Terrain");
  NumberRule(4,"Min Y (m)",-1000,5000);NumberRule(5,"Max Y (m)",-1000,5000);
  NumberRule(6,"Slope °",0,45);NumberRule(7,"Radius (m)",1,12,0.5m);
  NumberRule(13,"Relief (m)",0,2,0.01m);NumberRule(8,"Water (m)",0,500);
  Heading("Distribution");
  NumberRule(9,"Spacing (m)",0,96);NumberRule(10,"Chance %",0,100);NumberRule(11,"Max / region",0,64);
  Hint("Hard cap per 1024 × 1024 m region.");
  Heading("Yaw variants");MaskRule(12,new[]{"0°","90°","180°","270°"});
  Heading("Collision");
  var choices=new[]{"all","none"};
  section.Children.Add(Row(Btn("All solid",()=>{Rule(14,choices[0]);RefreshDetails();}),Btn("None",()=>{Rule(14,choices[1]);RefreshDetails();})));
  foreach(var obj in objects){
   string id=obj[0];bool solid=IsSolid(id);
   var toggle=Btn((solid?"Solid    ":"Off       ")+obj[3],()=>{
    string ids=String.Join(",",objects.Select(x=>x[0]).Where(k=>IsSolid(k)^(k==id)));
    Rule(14,ids.Length==0?"none":ids);RefreshDetails();
   },solid);
   toggle.HorizontalContentAlignment=HorizontalAlignment.Left;section.Children.Add(toggle);
  }
  section=inspector;section.Children.Add(Btn("Save Location Prefab",SaveScene,true));
 }
 bool IsSolid(string id){return location.Rules[14]=="all"||location.Rules[14].Split(',').Contains(id);}
 string marker;
 void Mark(string[] row){marker="marker\t"+String.Join("\t",row.Skip(4).Take(3))+"\t"+location.Rules[7]+"\t"+(row[1]=="Accepted"?"1":"0");}
 void SiteButton(string[] row){
  var b=ActionIcon("CenterView","X "+row[4]+"    Z "+row[6],row[1]+"   /   cell "+row[2]+", "+row[3],()=>{
   pose=row[7];Mark(row);Send(preview,marker);Send(preview,"goto\t"+pose);Notify(row[1]+"   /   X "+row[4]+"   Z "+row[6]);
  });
  b.IsEnabled=row[7]!="";b.HorizontalContentAlignment=HorizontalAlignment.Left;b.Background=Color(row[1]=="Accepted"?hot:panel);section.Children.Add(b);
 }
 string SurveyHeader{get{return "ARQ-SCENE\t2\t0\t100\t1\t1 100 3650 0 120 150 0";}}
 void ResetPlacement(){
  End(survey);survey=null;placement=false;candidates.Clear();pose=draft=null;
 }
 void ReturnLocal(){
  ResetPlacement();grid=true;StartPreview(false);RefreshDetails();UpdateRun();
 }
 void Survey(){
  if(playing||location==null||current==""||Alive(job))return;
  if(provider==null){Provider();if(provider==null)return;}
  int seed;
  if(!int.TryParse(placementSeed,out seed)||seed<0||seed>2000000000){Notify("Seed must be in 0..2000000000");return;}
  if(objects.Length==0){Notify("Add at least one mesh to this location.");return;}
  if(!File.Exists(provider.Binary(provider.Preview))){var page=location;Build("build",provider,true,()=>{if(page==location)Survey();});return;}
  End(survey);survey=null;
  var dir=Path.Combine(StateDir,"placement");Directory.CreateDirectory(dir);
  var file=Path.Combine(dir,"draft-"+Process.GetCurrentProcess().Id+".location");
  string snapshot=String.Join(" ",location.Rules)+"\n"+current.Replace('\x1e','\n');
  File.WriteAllText(file,snapshot,Utf);
  var info=Setup(provider.Binary(provider.Preview),"--sites "+seed,StateDir,StateDir);
  info.EnvironmentVariables["ARQ_STUDIO_ASSETS"]=provider.Assets;
  info.EnvironmentVariables["ARQ_LOCATION_DRAFT"]=file;
  Notify("Checking terrain   /   seed "+seed);
  var proc=Process.Start(info);survey=proc;
  var output=proc.StandardOutput.ReadToEndAsync();var errors=proc.StandardError.ReadToEndAsync();
  Task.Run(()=>{
   proc.WaitForExit();string lines=output.Result;string err=errors.Result;
   Post(()=>{
    if(proc!=survey)return;survey=null;
    if(proc.ExitCode!=0){Notify("Placement error   /   "+err.Trim());return;}
    if(snapshot!=String.Join(" ",location.Rules)+"\n"+current.Replace('\x1e','\n')){Notify("Template changed. Run Preview Placement again.");return;}
    candidates.Clear();
    foreach(string row in lines.Split('\n')){
     var item=row.TrimEnd('\r').Split('\t');if(item.Length==8&&item[0]=="#site")candidates.Add(item);
    }
    var first=candidates.FirstOrDefault(x=>x[1]=="Accepted")??candidates.FirstOrDefault(x=>x[7]!="");
    if(first==null){Notify("No candidate cells. Check the density and chance.");return;}
    placementSeed=seed.ToString();placement=true;draft=file;pose=first[7];Mark(first);grid=false;
    StartPreview(true);RefreshDetails();UpdateRun();
    Notify("Placement   /   seed "+seed+"   ·   "+first[1]+"   X "+first[4]+"   Z "+first[6]);
   });
  });
 }
}
