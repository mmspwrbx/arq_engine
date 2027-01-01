using System;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

partial class Studio {
 Grid materialDeck,materialDetails;
 FrameworkElement sceneDetails;
 double materialSplit=.46;
 Bench bench;
 void SaveCurrent(){
  if(activeWorkspace==3){if(bench!=null)bench.Save(false,false);}
  else if(activeWorkspace==2)SaveCode();else SaveScene();
 }
 void CloseMaterial(){
  if(bench!=null)bench.Dispose();
  bench=null;
  if(materialDeck!=null){materialDeck.Children.Clear();materialDetails.Children.Clear();}
 }
 void MaterialTab(){
  if(materialDeck.Children.Count>0){Workspace(3);return;}
  try{
   var catalog=Catalog(project);
   if(library==null||catalog.Length==0){Notify("No material profiles registered");return;}
   var e=catalog.First();string name;
   var file=Bindings(MaterialRoot(project)).Slots.TryGetValue(e.Slot.ToString(),out name)?Reference(MaterialRoot(project),name,".arqdef",".arqinst",".arqmat"):null;
   OpenMaterial(e,file);
  }catch(Exception e){Notify(e.Message);}
 }

 sealed class Origin {
  public string Title {get;set;}
  public string Source {get;set;}
  public string Pipeline {get;set;}
  public string Author {get;set;}
  public string Input {get;set;}
  public string Geometry {get;set;}
  public string[] Maps {get;set;}
 }
 sealed class Sources {
  public int Format {get;set;}
  public Origin[] Imported {get;set;}
  public Origin Packed {get;set;}
 }
 void ShowReference(string title,UIElement view,UIElement details){
  if(bench!=null&&!bench.CanDiscard())return;
  CloseMaterial();
  var dock=new DockPanel();
  Docked(dock,Block(LabelIcon("Object",title+"    ·    Read only",gold),panel,8));
  dock.Children.Add(Scroll(view));materialDeck.Children.Add(dock);
  materialDetails.Children.Add(Scroll(details));Workspace(3);
 }
 void Imported(Origin item){
  try{
   if(!File.Exists(Project.Local(project.Root,item.Input))||item.Source!="Blender"||!File.Exists(Project.Local(project.Root,item.Pipeline))||
    !File.Exists(Project.Local(project.Assets,item.Geometry)))throw new InvalidDataException("Unverified import pipeline");
   var info=new StackPanel{Margin=Gap(10)};
   foreach(var label in new[]{"Source    /    "+item.Source,"Edit in Blender",item.Author,"Pipeline",item.Pipeline,item.Input,item.Geometry}){
    var line=Text(label,label.StartsWith("Source")?gold:ink);line.TextWrapping=TextWrapping.Wrap;info.Children.Add(Block(line,well,6));
   }
   var tiles=new WrapPanel{Margin=Gap(12)};
   foreach(string map in item.Maps){
    using(var reader=new BinaryReader(File.OpenRead(Project.Local(project.Assets,map)))){
     int w=reader.ReadInt32(),h=reader.ReadInt32(),levels=reader.ReadInt32();
     if(w<1||h<1||w>8192||h>8192||levels<1||levels>16)throw new IOException("Invalid texture");
     var bytes=reader.ReadBytes(w*h*4);
     if(bytes.Length!=w*h*4)throw new IOException("Incomplete map");
     for(int i=0;i<bytes.Length;i+=4){byte r=bytes[i];bytes[i]=bytes[i+2];bytes[i+2]=r;}
     var tile=new StackPanel{Margin=Gap(5)};
     tile.Children.Add(new Image{Width=242,Height=242,Source=BitmapSource.Create(w,h,96,96,PixelFormats.Bgr32,null,bytes,w*4)});
     tile.Children.Add(Text(map+"   "+w+" × "+h+"   sRGB",muted,13));tiles.Children.Add(Block(tile,panel,6));
    }
   }
   ShowReference(item.Title,tiles,info);
  }catch(Exception e){Notify(e.Message);}
 }
 sealed partial class Bench {
  readonly TextBlock caption=Text("",gold,13);
  string definition;
  readonly TextBox newName=Box("");
  public bool CanDiscard(){
   return saved==doc.Encode()||MessageBox.Show(owner,"Discard unsaved material changes?","Material Studio",MessageBoxButton.OKCancel)==MessageBoxResult.OK;
  }
  public void Mount(){
   owner.materialDeck.Children.Add(root);owner.materialDetails.Children.Add(Scroll(inspector));
  }
  public void Dispose(){closed=true;timer.Stop();session.Dispose();}
  void AssignmentPanel(){
   string dir=MaterialRoot(owner.project);
   var panel=Group("Material");
   string type=definition!=null?"Instance":path==null?"Graph":path.EndsWith(".arqdef")?"Definition":path.EndsWith(".arqlook")?"Preset":"Variant";
   panel.Children.Add(Text("Source    /    "+compiler.Entry.Source+"    ·    "+type,gold));
   if(definition!=null)panel.Children.Add(Btn("Parent    /    "+definition,()=>owner.OpenMaterial(compiler.Entry,Reference(dir,definition,".arqdef"))));
   string current;
   bool assigned=Bindings(dir).Slots.TryGetValue(doc.Slot.ToString(),out current);
   var status=Text("World #"+doc.Slot+"    /    "+(assigned?current:"Original"),mint,13);status.TextWrapping=TextWrapping.Wrap;
   panel.Children.Add(status);
   var assign=Btn("Assign to world",()=>Assign(false),true);
   assign.IsEnabled=path!=null&&!path.EndsWith(".arqlook")&&doc.Draft=="";
   assign.ToolTip="Save a graph, variant or instance first. Uses the original fragment and graph RGB.";
   var reset=Btn("Restore original",()=>Assign(true));reset.IsEnabled=assigned;
   var buttons=new WrapPanel();buttons.Children.Add(assign);buttons.Children.Add(reset);panel.Children.Add(buttons);
   newName.ToolTip="Resource name without extension";newName.Margin=Gap(3);
   if(newName.Parent!=null)((Panel)newName.Parent).Children.Remove(newName);
   if(newName.Text=="")newName.Text=compiler.Entry.Stage+"-relief";
   panel.Children.Add(newName);
   var create=new WrapPanel();panel.Children.Add(create);
   create.Children.Add(Btn("+ Definition",()=>Save(true,false,".arqdef",newName.Text)));
   if(path!=null&&path.EndsWith(".arqdef"))create.Children.Add(Btn("+ Instance",()=>Save(true,false,".arqinst",newName.Text)));
  }
  void Assign(bool restore){
   try{
    string dir=MaterialRoot(owner.project);
    if(restore&&saved!=doc.Encode())throw new IOException("Save changes or reopen the material before restoring");
    if(!restore){
     if(saved!=doc.Encode()||saved!=owner.ReadLook(path).Encode())throw new IOException("Save your changes or reopen the file before assigning");
     if(lastGood!=saved){pendingSave=saved;finishSave=()=>Assign(false);Queue(1);return;}
     string note;compiler.Generate(doc,out note,true);
    }
    Bind(dir,compiler.Root,doc.Slot,restore?null:Path.GetFileName(path));
    Inspect();owner.Notify(message.Text=compiler.Entry.Title+"    /    "+(restore?"Original restored":"Assigned "+Path.GetFileName(path))+"    ·    Rebuild game to apply");
    if(restore)owner.OpenMaterial(compiler.Entry,null);
   }catch(Exception e){Error(e);}
  }
 }
}
