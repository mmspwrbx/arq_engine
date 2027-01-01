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
 // publishDiagnostics is a complete replacement for one URI, including empty lists.
 sealed class Issue {
  public string File,Message,Source;
  public int Line,Column,Severity;
 }
 readonly Dictionary<string,List<Issue>> reports=new Dictionary<string,List<Issue>>(StringComparer.OrdinalIgnoreCase);
 readonly HashSet<string> serverErrors=new HashSet<string>();
 readonly List<TextBlock> buildMessages=new List<TextBlock>();
 static readonly string[] severityNames={"","Error","Warning","Info","Hint"};
 static readonly string[] severityColors={ink,"#FF967F","#F4C278",gold,muted};
 bool ProjectFile(string file){
  if(project==null||!file.StartsWith(project.Root+"\\",StringComparison.OrdinalIgnoreCase))return false;
  return !Regex.IsMatch(file.Substring(project.Root.Length),@"\\(vendor|target|dist|\.git)\\",RegexOptions.IgnoreCase);
 }
 void PublishDiagnostics(object p){
  Uri uri;
  if(!Uri.TryCreate(Get(p,"uri") as string,UriKind.Absolute,out uri)||!uri.IsFile||uri.IsUnc)return;
  string file=Path.GetFullPath(uri.LocalPath);
  if(!ProjectFile(file))return;
  var version=Get(p,"version");
  if(version is int&&docs.Any(t=>String.Equals(t.File,file,StringComparison.OrdinalIgnoreCase)&&t.Version>(int)version))return;
  var issues=new List<Issue>();
  var unique=new HashSet<string>();
  foreach(var entry in Many(Get(p,"diagnostics"))){
   var start=Get(Get(entry,"range"),"start");
   int severity=Convert.ToInt32(Get(entry,"severity"));
   var issue=new Issue{File=file,Message=Get(entry,"message") as string??"",
    Source=Get(entry,"source") as string??"rust-analyzer",
    Line=1+Convert.ToInt32(Get(start,"line")),Column=1+Convert.ToInt32(Get(start,"character")),
    Severity=severity>=1&&severity<=4?severity:3};
   if(unique.Add(issue.Line+":"+issue.Column+":"+issue.Severity+":"+issue.Message))issues.Add(issue);
  }
  if(issues.Count>0)reports[file]=issues;
  else if(!reports.Remove(file))return;
  RefreshProblems();
 }
 void RefreshProblems(){
  if(problems==null)return;
  var all=reports.Values.SelectMany(list=>list).OrderBy(i=>i.Severity).ThenBy(i=>i.File).ThenBy(i=>i.Line).ToList();
  int count=all.Count+buildMessages.Count;
  lower[1].Content=count==0?"Debugger":"Debugger ("+count+")";
  AnalyzerStatus();
  if(lowerTab!=2)return;
  problems.Items.Clear();
  foreach(var row in buildMessages)problems.Items.Add(row);
  foreach(var issue in all){
   var where=Project.Relative(project.Root,issue.File)+":"+issue.Line+":"+issue.Column;
   var label=severityNames[issue.Severity]+"   ·   "+issue.Source+"   ·   "+where+"     "+issue.Message.Split('\n')[0].Trim();
   var b=Text(label,severityColors[issue.Severity],13);
   b.Margin=Gap(4);b.ToolTip=issue.Message;
   if(Editable(issue.File)){
    b.Cursor=Cursors.Hand;
    b.MouseLeftButtonUp+=(s,e)=>Go(issue.File,issue.Line,issue.Column);
   }
   problems.Items.Add(b);
  }
 }
 void AnalyzerStatus(){
  if(!ready||analyzerStatus==null)return;
  List<Issue> list;
  if(active==null||!Rust(active)||!reports.TryGetValue(active.File,out list)){
   analyzerStatus.Text="rust-analyzer   /   connected";analyzerStatus.Foreground=Color(mint);return;
  }
  int level=list.Min(x=>x.Severity);
  analyzerStatus.Foreground=Color(severityColors[level]);
  analyzerStatus.Text="rust-analyzer   /   "+String.Join("   ",list.GroupBy(x=>x.Severity).OrderBy(g=>g.Key).Select(g=>severityNames[g.Key]+" "+g.Count()));
 }
 void AnalyzerError(string text){
  string summary=Regex.Replace(text,@"^.*?\bERROR\s+","").Trim();
  if(summary.Contains("can't load standard library"))summary="Standard library unavailable. Install rust-src for the active Rust toolchain.";
  if(serverErrors.Add(summary))Log("rust-analyzer error   /   "+summary);
 }
}
