using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Globalization;
class StudioTests {
 [STAThread] static int Main(string[] args){
  try{System.Threading.Thread.CurrentThread.CurrentCulture=CultureInfo.InvariantCulture;Studio.Exercise(args[0]);return 0;}
  catch(Exception e){Console.Error.WriteLine(e);return 1;}
 }
}
partial class Studio {
 static void Shot(string name,Snapshot snap){
  var enc=new PngBitmapEncoder();enc.Frames.Add(BitmapFrame.Create(snap.Image));
  using(var f=File.Create(Kit+"/"+name+".png"))enc.Save(f);
  Console.WriteLine(name+"   "+snap.Info);
 }
 static void Rejected(Action test,string id){
  try{test();}catch(InvalidDataException e){Console.WriteLine("Rejected "+id+"   "+e.Message);return;}
  throw new Exception("Expected rejection of "+id);
 }
 public static void Exercise(string root){
  var p=Project.Load(root,Engine);
  var archive=new MaterialArchive(Path.Combine(p.Assets,"assets.vk"));
  Console.WriteLine("Textures "+archive.Images.Count+" slots "+archive.Slots.Count+" models "+archive.Models.Count);
  var entries=Catalog(p);
  var app=new Application();var owner=new Studio();owner.project=p;owner.library=archive;owner.libraryPath=Path.Combine(p.Assets,"assets.vk");

  owner.scenePath=p.Scene;owner.provider=p;owner.BuildShell();
  owner.MaterialTab();
  if(owner.activeWorkspace!=3||owner.bench==null)throw new Exception("Material workspace did not open");
  owner.bench.CheckReopen();owner.CloseMaterial();
  foreach(var item in new System.Web.Script.Serialization.JavaScriptSerializer().Deserialize<Sources>(ResourceText(Project.Local(MaterialRoot(p),"sources.json"))).Imported){
   owner.Imported(item);
   if(owner.bench!=null||owner.materialDetails.Children.Count!=1)throw new Exception("Expected a read-only import");
   Console.WriteLine("Read-only import verified: "+item.Title);owner.CloseMaterial();
  }
  var quick=new Compiler(p,archive,entries.First());
  var test=new Bench(owner,quick,quick.Default(),null);
  test.TestResources();
  if(Environment.GetEnvironmentVariable("ARQ_TEST_EDIT")=="1"){
   var variant=Directory.GetFiles(MaterialRoot(p),"*.arqmat").Select(x=>ResolveLook(MaterialRoot(p),x)).First(x=>x.Slot==quick.Entry.Slot);
   for(int i=0;i<5;i++)Bench.TestHistory(owner,quick,variant).Dispose();return;
  }
  foreach(string file in Directory.GetFiles(MaterialRoot(p),"*.arqmat").OrderBy(x=>x)){
   var b=Look.Decode(File.ReadAllText(file));
   var e=entries.Single(v=>v.Slot==b.Slot);
   var c=new Compiler(p,archive,e);
   var a=c.Default();
   string name=e.Stage;
   Console.WriteLine(name+" "+c.Root);
   c.Validate(b);string fileCopy=Path.Combine(c.Root,"roundtrip.arqmat");
   SaveLook(c.Root,fileCopy,c.Root,a,null);SaveLook(c.Root,fileCopy,c.Root,b,a.Encode());
   if(Look.Decode(File.ReadAllText(fileCopy)).Encode()!=b.Encode())throw new Exception("Variant roundtrip");
   if(archive.Thumbnail(0)==null||c.AllMaps.Count==0)throw new Exception("Missing maps");
   Console.WriteLine(c.Archive.Fields(e.Slot,Path.Combine(p.Assets,"layouts.json")).Split('\n')[0]);
   using(var session=new MaterialSession(c)){
    var baseShot=session.Render(a,-3,0,0,5);Shot(name+"-A",baseShot);
    var result=session.Render(b,-3,0,0,5);Shot(name+"-B",result);
    if(File.ReadAllBytes(Kit+"/"+name+"-A.png").SequenceEqual(File.ReadAllBytes(Kit+"/"+name+"-B.png")))throw new Exception("No change in rendered variant");
    if(e==entries[0]){
     var tweaked=b.Copy();tweaked.Scalar=.64;
     int programs=Directory.GetDirectories(c.Root,"v*").Length;
     Shot("parameter",session.Render(tweaked,-3,0,0,1));
     if(programs!=Directory.GetDirectories(c.Root,"v*").Length||File.ReadAllBytes(Kit+"/parameter.png").SequenceEqual(File.ReadAllBytes(Kit+"/"+name+"-B.png")))throw new Exception("Uniform update");
     Console.WriteLine("Parameter changed frame without recompiling");
     session.Render(b,-3,0,0,1);
     Bench.ExerciseUI(owner,c,b,baseShot,result);
     Rejected(()=>SpirvInterface.Check(c.Source("f.spv"),c.Source("v.spv")),"SPIR-V stage");
    }
    if(e==entries[0]){
     var bad=b.Copy();bad.Nodes[0].Pins[0]=1;Rejected(()=>Wires.Check(bad),"cycle");
     bad=b.Copy();bad.Nodes[0].Pins[0]=5;Rejected(()=>Wires.Check(bad),"type");
     bad=b.Copy();bad.Draft=c.Fragment.Replace("binding=0","binding=29");Rejected(()=>session.Render(bad,-3,0,0,1),"binding");
     bad=b.Copy();bad.Draft=c.Fragment.Replace("void main(){","void main(){BROKEN_SHADER;");
     Rejected(()=>session.Render(bad,-3,0,0,1),"compile");
     Shot(name+"-rollback",session.Render(b,-3,0,0,1));
     if(!File.ReadAllBytes(Kit+"/"+name+"-B.png").SequenceEqual(File.ReadAllBytes(Kit+"/"+name+"-rollback.png")))throw new Exception("Last good frame changed");
     bool changed=false;
     foreach(string key in b.Maps.Keys.Where(k=>b.Maps[k]>0).OrderByDescending(k=>int.Parse(k))){
      var tex=b.Copy();
      int old=b.Maps[key];
      tex.Maps[key]=Enumerable.Range(0,archive.Images.Count).Last(k=>k<old&&archive.Images[k].Layers==1&&archive.Images[k].Format==5);
      Shot("map-swap",session.Render(tex,-3,0,0,1));
      if(!File.ReadAllBytes(Kit+"/"+name+"-B.png").SequenceEqual(File.ReadAllBytes(Kit+"/map-swap.png"))){
       Console.WriteLine("Texture changed pixels   b"+key+"   "+old+" -> "+tex.Maps[key]);changed=true;break;
      }
     }
     if(!changed)throw new Exception("No visible texture replacement");
    }
    Shot(name+"-sphere",session.Render(b,-1,.3,.2,1));
    if(e==entries[0]){
     var full=CheckAllNodes(c,b);Shot("graph-all",session.Render(full,-1,.3,.2,1));
     foreach(var preset in Directory.GetFiles(MaterialRoot(p),"*.arqlook")){
      var state=Look.Decode(File.ReadAllText(preset));if(state.Slot!=b.Slot)continue;
      c.Validate(state);Shot("preset",session.Render(state,-3,0,0,2));
     }
     var custom=b.Copy();custom.Draft=c.Fragment.Insert(c.Fragment.LastIndexOf('}'),"\noutPixel.rgb *= vec3(0.35,0.65,0.9);\n");
     Shot("fragment",session.Render(custom,-3,0,0,1));
     Shot("restored",session.Render(b,-3,0,0,1));
     if(!File.ReadAllBytes(Kit+"/"+name+"-B.png").SequenceEqual(File.ReadAllBytes(Kit+"/restored.png")))throw new Exception("A/B restoration failed");
     Shot(name+"-cube",session.Render(b,-2,.6,.4,1));
     Shot(name+"-model",session.Render(b,archive.Models.FindIndex(x=>x.Slot!=b.Slot&&x.Count>10000),.4,.3,1));
    }
   }
  }
 }
}

partial class Studio {
 static Look CheckAllNodes(Compiler c,Look b){
  var graph=c.Default();
  var unused=Wires.Add(graph,"Float",0,0);
  string note;c.Generate(graph,out note);
  if(!note.StartsWith("Unused"))throw new Exception("Expected unused warning");
  Func<string,int[],int> add=(kind,inputs)=>{
   var node=Wires.Add(graph,kind,0,0);
   node.Pins=inputs;node.Binding=c.Tex.Keys.First();return node.Id;
  };
  Func<string,int> leaf=kind=>add(kind,new int[0]);
  int acc=add("Texture Sample",new[]{leaf("UV")});
  foreach(string kind in new[]{"Wind","Normal","Vector","World Position","Color","Surface"})
   acc=add("Add",new[]{acc,leaf(kind)});
  int noise=add("Relief",new[]{add("Noise",new[]{acc}),leaf("Slope")});
  int output=add("Color Ramp",new[]{noise,acc,leaf("Color")});
  foreach(string kind in new[]{"Slope","Height","Time","Season","Snow","Float"}){
   int value=add("Clamp",new[]{leaf(kind)});
   output=add("Mix",new[]{output,acc,value});
  }
  graph.Nodes[0].Pins[0]=add("Multiply",new[]{output,leaf("Color")});
  c.Compile(graph,-3,5000);Console.WriteLine("All node kinds compiled");return graph;
 }
 sealed partial class Bench {
  public void CheckReopen(){
   timer.Stop();string file;
   if(Bindings(MaterialRoot(owner.project)).Slots.TryGetValue(doc.Slot.ToString(),out file)){
    if(Path.GetFileName(path)!=file||doc.Encode()!=owner.ReadLook(path).Encode())throw new Exception("Reopened wrong assignment");
    if(file.EndsWith(".arqinst")&&(!fragment.IsReadOnly||plane.IsHitTestVisible))throw new Exception("Parent graph editable in instance");
   }
   var snapshot=doc.Encode();Page(1);owner.Workspace(0);owner.MaterialTab();
   if(owner.bench!=this||tab!=1||snapshot!=doc.Encode())throw new Exception("Lost workspace draft");
   Console.WriteLine("Reopened "+(file??"original")+" / slot "+doc.Slot+" / scalar "+doc.Scalar+" / nodes "+doc.Nodes.Count);
  }
  public void TestResources(){
   Terrain();timer.Stop();string expected=doc.Encode();
   Switch(0);Switch(1);timer.Stop();
   if(expected!=doc.Encode())throw new Exception("A/B roundtrip: "+message.Text+" / "+doc.Encode());
   var dir=compiler.Root;
   SaveLook(dir,Path.Combine(dir,"test.arqdef"),dir,doc,null);
   doc.Color[0]=.89;
   SaveLook(dir,Path.Combine(dir,"test.arqinst"),dir,doc,null,"test.arqdef");
   if(ResolveLook(dir,"test.arqinst").Encode()!=doc.Encode()||ResolveLook(dir,"test.arqdef").Encode()!=expected)throw new Exception("Instance sharing");
   Bind(dir,dir,doc.Slot,"test.arqinst");
   if(Bindings(dir).Slots[doc.Slot.ToString()]!="test.arqinst")throw new Exception("Assignment");
   Rejected(()=>Bind(dir,dir,doc.Slot,"../test.arqinst"),"outside project");
   Bind(dir,dir,doc.Slot,null);if(Bindings(dir).Slots.Count!=0)throw new Exception("Restore");
   Dispose();Console.WriteLine("Graph, definition, instance, assignment and restore OK");
  }
  public static Bench TestHistory(Studio owner,Compiler c,Look b){
   var view=new Bench(owner,c,b.Copy(),null);
   view.timer.Stop();
   var before=view.doc.Encode();view.Change(()=>view.doc.Sun=.4);view.History(false);
   GC.Collect();GC.WaitForPendingFinalizers();
   if(view.doc.Encode()!=before)throw new Exception("Undo failed");
   view.History(true);if(view.doc.Sun!=.4)throw new Exception("Redo failed");
   view.History(false);view.Switch(0);view.Switch(1);
   if(view.doc.Encode()!=before)throw new Exception("A/B changed resource");
   view.timer.Stop();
   return view;
  }
  public static void ExerciseUI(Studio owner,Compiler c,Look b,Snapshot a,Snapshot result){
   var view=TestHistory(owner,c,b);
   view.image.Source=result.Image;view.statsA.Text="A     "+a.Info;view.statsB.Text="B     "+result.Info;
   view.message.Text="Vulkan    /    World    /    "+result.Info;view.statsB.Foreground=Color(mint);
   var panel=view.root;panel.Background=Color(bg);
   panel.Measure(new Size(1560,1040));panel.Arrange(new Rect(0,0,1560,1040));panel.UpdateLayout();
   view.Fit();panel.UpdateLayout();
   var bitmap=new RenderTargetBitmap(1560,1040,96,96,PixelFormats.Pbgra32);
   bitmap.Render(panel);
   Shot("MaterialStudio",new Snapshot{Image=bitmap,Info="Offscreen WPF layout, undo, redo, A/B OK"});
   view.Page(1);view.message.Text="surface.f.glsl:25: test";view.Jump();
   if(view.fragment.TextArea.Caret.Line!=25)throw new Exception("Line jump");
   view.session.Dispose();
  }
 }
}
