using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;

partial class Studio {
 // Explicit acceptance mode for a trusted staged project. Use the same command
 // handlers as the UI, with a private profile and no interactive desktop input.
 bool verifying;
 int? verifyExit;
 static void TraceVerification(string text){
  File.AppendAllText(Path.Combine(StateDir,"verify.log"),text+Environment.NewLine);
 }
 static void VerifyProject(Application app,string root){
  app.ShutdownMode=ShutdownMode.OnExplicitShutdown;
  app.DispatcherUnhandledException+=(s,e)=>{
   TraceVerification(e.Exception.ToString());e.Handled=true;app.Shutdown(1);
  };
  app.Startup+=async (s,e)=>{
   Studio editor=null;
   int result=1;
   try{
    TraceVerification("Open "+root+" from "+Kit);
    var project=Project.Load(root,Engine);
    if(!project.Stage||project.Preview=="")throw new IOException("Expected a staged world project");
    editor=new Studio{verifying=true};
    await editor.Accept(project);
    result=0;
   }catch(Exception error){TraceVerification(error.ToString());}
   finally{
    if(editor!=null&&editor.project!=null)editor.ShutdownProject();
    app.Shutdown(result);
   }
  };
  Environment.ExitCode=app.Run();
 }
 async Task Expect(string step,Func<bool> done,int seconds=90){
  var timer=System.Diagnostics.Stopwatch.StartNew();
  while(!done()){
   if(timer.Elapsed.TotalSeconds>seconds)throw new TimeoutException(step);
   await Task.Delay(100);
  }
  TraceVerification("PASS "+step);
 }
 bool WorldReady(){return header!=null&&Alive(preview)&&camera.Text.StartsWith("XYZ");}
 async Task Accept(Project p){
  Open(p,false);
  surface.Width=960;surface.Height=540;
  await Expect("3D world",WorldReady,240);
  Workspace(2);
  await Expect("Script + analyzer",()=>active!=null&&ready);
  Workspace(0);
  ActivateScene(Directory.GetFiles(LocationFolder,"*.location").OrderBy(x=>x).First(),false);
  await Expect("Location Prefab",()=>location!=null&&header!=null&&objects.Length>0&&Alive(preview));
  Survey();
  await Expect("Preview Placement",()=>placement&&candidates.Any(x=>x[1]=="Accepted")&&WorldReady());
  ActivateScene(p.Scene,false);
  MaterialTab();
  await Expect("Material Vulkan preview",()=>activeWorkspace==3&&bench!=null&&bench.HasPreview);
  Workspace(0);
  await Expect("Return to 3D",WorldReady);
  Run();
  await Expect("Build and Play",()=>{
   if(job==null&&!playing&&(!compiled||verifyExit!=0))throw new IOException("Build or Play failed");
   return verifyExit==0;
  },240);
  await Expect("Stop restored world",WorldReady);
 }
}
