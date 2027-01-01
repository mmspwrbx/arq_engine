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

using System.Web.Script.Serialization;
using System.Collections;
partial class Studio{
 Process server;bool ready;int serial;
 readonly Dictionary<int,Action<object>> requests=new Dictionary<int,Action<object>>();
 readonly HashSet<Tab> changes=new HashSet<Tab>();
 static JavaScriptSerializer Json(){return new JavaScriptSerializer{MaxJsonLength=16000000,RecursionLimit=100};}
 static object Get(object obj,string key){var d=obj as Dict;return d!=null&&d.ContainsKey(key)?d[key]:null;}
 static IEnumerable<object> Many(object arr){return arr is IList?((IList)arr).Cast<object>():Enumerable.Empty<object>();}
 static string PathUri(string p){return new Uri(p).AbsoluteUri;}
 static object Identifier(Tab t){return new{uri=PathUri(t.File)};}
 static bool Rust(Tab t){return t.File.EndsWith(".rs");}
 static readonly string Unavailable="rust-analyzer unavailable   /   rustup component add rust-analyzer or set ARQ_RUST_ANALYZER";
 void StartAnalyzer(){
  var binary=Environment.GetEnvironmentVariable("ARQ_RUST_ANALYZER");
  string sdk=File.Exists(Kit+@"\rust-analyzer.exe")?Kit:Engine+@"\target\editor-project-system";
  if(String.IsNullOrEmpty(binary))binary=File.Exists(sdk+@"\rust-analyzer.exe")?sdk+@"\rust-analyzer.exe":"rust-analyzer.exe";
  var info=Setup(binary,"",project.Root,project.Work);
  var rust=Environment.GetEnvironmentVariable("RUSTUP_HOME")??Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),".rustup");
  var bin=rust+@"\toolchains\stable-x86_64-pc-windows-msvc\bin";
  // Prefer the active rustup component. Only use the private SDK cache for a matching compiler.
  string toolchain=Path.GetDirectoryName(bin),src=Path.Combine(toolchain,@"lib\rustlib\src\rust\library");
  var manifest=Path.Combine(toolchain,@"lib\rustlib\multirust-channel-manifest.toml");
  if(!File.Exists(Path.Combine(src,@"core\src\lib.rs"))&&File.Exists(manifest)){
   var version=Regex.Match(File.ReadAllText(manifest),@"\[pkg\.rust-src\]\s+version\s*=\s*""(\d+\.\d+\.\d+)");
   if(version.Success)src=Path.Combine(sdk,"rust-src-"+version.Groups[1].Value,@"rust-src\lib\rustlib\src\rust\library");
  }
  var cargo=new Dict{{"buildScripts",new{enable=true}},{"extraArgs",new[]{"--offline","--locked"}}};
  if(File.Exists(Path.Combine(src,@"core\src\lib.rs"))){
   info.EnvironmentVariables["RUST_SRC_PATH"]=src;
   cargo["sysrootSrc"]=src;
  }
  info.EnvironmentVariables["PATH"]=bin+";"+info.EnvironmentVariables["PATH"];
  info.EnvironmentVariables["CARGO_HOME"]=project.Root+@"\target\offline";
  info.EnvironmentVariables["CARGO_TARGET_DIR"]=project.Work+@"\analyzer";
  info.EnvironmentVariables["RAYON_NUM_THREADS"]="2";
  var tools=Engine+@"\target\toolchain";
  info.EnvironmentVariables["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"]=tools+@"\lld-link.exe";
  info.EnvironmentVariables["LIB"]=tools+@"\lib";
  var flags=new[]{"link-arg="+tools+@"\lib\runtime.obj","link-arg="+tools+@"\lib\entry.lib","link-arg=/include:_tls_used","link-arg=ucrtbase.lib","link-arg=vcruntime140.lib","link-arg=vcruntime140_1.lib","link-arg=/nodefaultlib:msvcrt"};
  info.EnvironmentVariables["CARGO_ENCODED_RUSTFLAGS"]=String.Join("\x1f",flags.Select(f=>"-C"+f));
  try{
   var proc=Process.Start(info);server=proc;
   proc.ErrorDataReceived+=(s,e)=>{if(e.Data!=null&&e.Data.Contains("ERROR"))Post(()=>{if(server==proc)AnalyzerError(e.Data);});};proc.BeginErrorReadLine();
   Task.Run(()=>ReadServer(proc));
   var root=PathUri(project.Root);
   Ask("initialize",new{processId=Process.GetCurrentProcess().Id,rootUri=root,workspaceFolders=new[]{new{uri=root,name=project.Name}},
    capabilities=new{textDocument=new{hover=new{contentFormat=new[]{"plaintext"}},completion=new{completionItem=new{snippetSupport=false}}}},
    initializationOptions=new{cargo=cargo,procMacro=new{enable=true},checkOnSave=true,numThreads=2}},
    r=>{ready=true;analyzerStatus.Text="●   rust-analyzer   /   connected";Tell("initialized",new{});foreach(var t in docs)DidOpen(t);});
  }catch(Exception e){analyzerStatus.Text=Unavailable;Log(e.Message);}
 }
 void ReadServer(Process proc){
  try{
   var input=proc.StandardOutput.BaseStream;var json=Json();
   while(true){
    var header=new StringBuilder();int ch;
    while((ch=input.ReadByte())>=0){header.Append((char)ch);if(header.Length>8192)throw new IOException("Invalid LSP header");if(ch==10&&header.ToString().EndsWith("\r\n\r\n"))break;}
    if(ch<0)break;
    int len=int.Parse(Regex.Match(header.ToString(),@"(?i)Content-Length:\s*(\d+)").Groups[1].Value);if(len<1||len>16000000)throw new IOException("Invalid LSP payload");
    var bytes=new byte[len];int pos=0;while(pos<len){int n=input.Read(bytes,pos,len-pos);if(n==0)throw new EndOfStreamException();pos+=n;}
    var message=json.DeserializeObject(Utf.GetString(bytes)) as Dict;
    Post(()=>{if(server==proc)Receive(message);});
   }
  }catch(Exception ex){Post(()=>{if(server==proc)Log(ex.Message);});}
  Post(()=>{if(server==proc){ready=false;analyzerStatus.Text=Unavailable;}});
 }
 void WriteServer(object value){
  if(!Alive(server))return;
  try{
   var data=Utf.GetBytes(Json().Serialize(value));var header=Encoding.ASCII.GetBytes("Content-Length: "+data.Length+"\r\n\r\n");
   var output=server.StandardInput.BaseStream;output.Write(header,0,header.Length);output.Write(data,0,data.Length);output.Flush();
  }catch(IOException){ready=false;analyzerStatus.Text=Unavailable;}
 }
 void Tell(string method,object args){WriteServer(new{jsonrpc="2.0",method=method,@params=args});}
 void Ask(string method,object args,Action<object> then){int id=++serial;requests[id]=then;WriteServer(new{jsonrpc="2.0",method=method,id=id,@params=args});}
 void DidOpen(Tab t){if(ready&&Rust(t))Tell("textDocument/didOpen",new{textDocument=new{uri=PathUri(t.File),languageId="rust",version=++t.Version,text=t.Box.Text}});}
 void DidChange(Tab t){if(ready&&Rust(t))Tell("textDocument/didChange",new{textDocument=new{uri=PathUri(t.File),version=++t.Version},contentChanges=new[]{new{text=t.Box.Text}}});}
 void Receive(Dict msg){
  string method=Get(msg,"method") as string;object id=Get(msg,"id");var p=Get(msg,"params");
  if(method==null&&id!=null){
   Action<object> cb;if(requests.TryGetValue(Convert.ToInt32(id),out cb)){requests.Remove(Convert.ToInt32(id));if(Get(msg,"error")!=null)Log("LSP   "+Get(Get(msg,"error"),"message"));else cb(Get(msg,"result"));}return;
  }
  if(id!=null)WriteServer(new{jsonrpc="2.0",id=id,result=(object)null});
  if(method!="textDocument/publishDiagnostics")return;
  PublishDiagnostics(p);
 }
 void Query(string what,int ln=-1,int col=-1){
  if(!ready||active==null||!Rust(active))return;
  var t=active;var box=t.Box;if(changes.Remove(t))DidChange(t);
  int offset=box.CaretOffset;
  Ask("textDocument/"+what,new{textDocument=Identifier(t),position=new{line=ln<0?box.TextArea.Caret.Line-1:ln,character=col<0?box.TextArea.Caret.Column-1:col}},r=>{
   if(active!=t||r==null)return;
   if(what=="definition"){
    var place=Many(r).FirstOrDefault()??r;var start=Get(Get(place,"range"),"start");string uri=Get(place,"uri") as string;if(uri==null)return;
    var file=new Uri(uri).LocalPath;
    if(file.StartsWith(project.Root+"\\",StringComparison.OrdinalIgnoreCase))Go(file,Convert.ToInt32(Get(start,"line"))+1,Convert.ToInt32(Get(start,"character"))+1);else Notify("External definition   /   "+file);
   }else if(what=="hover"){
    var contents=Get(r,"contents");var tip=Get(contents,"value") as string??contents as string;
    if(tip!=null){var h=new ToolTip{Content=tip,PlacementTarget=box,Background=Color(panel),Foreground=Color(ink),MaxWidth=550};h.IsOpen=true;Task.Delay(3200).ContinueWith(_=>Post(()=>h.IsOpen=false));}
   }else{
    if(box.CaretOffset!=offset)return;
    var m=Menu();foreach(var suggestion in Many(Get(r,"items")??r).Take(20)){
     string label=Get(suggestion,"label") as string;
     string text=Get(Get(suggestion,"textEdit"),"newText") as string??Get(suggestion,"insertText") as string??label;
     MenuItem(m,label,()=>{var prefix=Regex.Match(box.Text.Substring(0,offset),@"\w*$");box.Document.Replace(prefix.Index,prefix.Length,text);box.CaretOffset=prefix.Index+text.Length;box.Focus();});
    }
    if(m.Items.Count>0){m.PlacementTarget=box;m.IsOpen=true;}
   }
  });
 }
}
