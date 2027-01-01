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


// Node IDs are local to the resource. Inputs store upstream IDs, not UI object references.
sealed class MatNode {
 public int Id;
 public string Kind;
 public double X,Y;
 public int[] Pins=new int[0];
 public double[] V=new double[]{.6,.6,.6};
 public int Binding=0;
}
sealed class Look {
 public int Format=1,Slot;
 public double[] Color;
 public double Scalar;
 public double Sun=1,Haze=0,Background=.05;
 public Dictionary<string,int> Maps=new Dictionary<string,int>();
 public List<MatNode> Nodes=new List<MatNode>();
 public string Draft="";
 // Reflection order can change after a GC. History and disk conflict checks
 // compare canonical snapshots, including stable ordering for bindings.
 public string Encode(){
  var fields=new SortedDictionary<string,object>(StringComparer.Ordinal){
   {"Format",Format},{"Slot",Slot},{"Color",Color},{"Scalar",Scalar},{"Sun",Sun},
   {"Haze",Haze},{"Background",Background},{"Draft",Draft},
   {"Maps",new SortedDictionary<string,int>(Maps,StringComparer.Ordinal)},
   {"Nodes",Nodes.Select(n=>new SortedDictionary<string,object>(StringComparer.Ordinal){
    {"Id",n.Id},{"Kind",n.Kind},{"X",n.X},{"Y",n.Y},{"Pins",n.Pins},{"V",n.V},{"Binding",n.Binding}
   }).ToArray()}
  };
  return new JavaScriptSerializer().Serialize(fields);
 }
 public static Look Decode(string json){return new JavaScriptSerializer().Deserialize<Look>(json);}
 public Look Copy(){return Decode(Encode());}
}
static class Wires {
 public static readonly Dictionary<string,string> Types=new Dictionary<string,string>{
  // Result, then input types. c is linear RGB or vector. u is UV.
  {"Material Output","-c"},{"Surface","c"},{"Color","c"},{"Float","f"},{"Vector","c"},
  {"Texture Sample","cu"},{"UV","u"},{"Normal","c"},{"Mix","cccf"},{"Multiply","ccc"},
  {"Add","ccc"},{"Clamp","ff"},{"Color Ramp","cfcc"},{"Noise","fc"},{"World Position","c"},
  {"Relief","fff"},{"Slope","f"},{"Height","f"},{"Time","f"},{"Wind","c"},{"Snow","f"},{"Season","f"}
 };
 public static MatNode Add(Look doc,string kind,double x,double y){
  var n=new MatNode{Id=doc.Nodes.Select(a=>a.Id).DefaultIfEmpty().Max()+1,Kind=kind,X=x,Y=y,Pins=new int[Types[kind].Length-1]};
  doc.Nodes.Add(n);return n;
 }
 public static string Num(double n){
  if(!(n>=-10000&&n<=10000))throw new InvalidDataException("Invalid numeric value");
  return n.ToString("0.0######",CultureInfo.InvariantCulture);
 }
 public static string Vec(double[] c){
  if(c==null||c.Length!=3)throw new InvalidDataException("Expected 3 channels");
  return "vec3("+String.Join(",",c.Select(Num))+")";
 }
 public static void Check(Look doc){
  if(doc.Nodes==null||doc.Nodes.Count>128||doc.Nodes.Count(n=>n.Kind=="Material Output")!=1)throw new InvalidDataException("Use one output and up to 128 nodes");
  var map=doc.Nodes.ToDictionary(n=>n.Id);
  var active=new HashSet<int>();var done=new HashSet<int>();
  Action<int> visit=null;
  visit=id=>{
   if(done.Contains(id))return;
   if(!active.Add(id))throw new InvalidDataException("Cycle at node "+id);
   MatNode n;
   if(id<1||id>1000000||!map.TryGetValue(id,out n)||!Types.ContainsKey(n.Kind)||n.Pins.Length!=Types[n.Kind].Length-1||n.V.Length!=3||!(Math.Abs(n.X)<100000&&Math.Abs(n.Y)<100000))throw new InvalidDataException("Invalid node "+id);
   Vec(n.V);
   for(int i=0;i<n.Pins.Length;i++){
    int src=n.Pins[i];if(src==0)continue;
    visit(src);
    if(Types[map[src].Kind][0]!=Types[n.Kind][i+1])throw new InvalidDataException("Type mismatch at "+n.Kind+" input "+(i+1));
   }
   active.Remove(id);done.Add(id);
  };
  foreach(var n in doc.Nodes)visit(n.Id);
 }
 public static string Emit(Look doc,Dictionary<int,string> textures,out string note){
  Check(doc);
  var map=doc.Nodes.ToDictionary(n=>n.Id);var used=new HashSet<int>();
  var body=new StringBuilder();
  Func<int,string> eval=null;
  eval=id=>{
   if(id==0)throw new InvalidDataException("Connect all inputs on the output path");
   var n=map[id];string key="arqNode"+id;
   if(!used.Add(id))return key;
   string[] p=n.Pins.Select(eval).ToArray();
   string result;
   switch(n.Kind){
   case "Material Output":body.AppendLine("outPixel.rgb = "+p[0]+";");return "";
   case "Surface":result="outPixel.rgb";break;
   case "Color":case "Vector":result=Vec(n.V);break;
   case "Float":result=Num(n.V[0]);break;
   case "UV":result="UV";break;
   case "Normal":result="normalize(mat3(inverse(vw))*NORMAL)";break;
   case "Texture Sample":
    if(!textures.ContainsKey(n.Binding))throw new InvalidDataException("Select a compatible 2D sampler");
    result="texture("+textures[n.Binding]+","+p[0]+").rgb";break;
   case "Mix":result="mix("+String.Join(",",p)+")";break;
   case "Multiply":result=p[0]+" * "+p[1];break;
   case "Add":result=p[0]+" + "+p[1];break;
   case "Clamp":result="clamp("+p[0]+",0.,1.)";break;
   case "Color Ramp":result="mix("+p[1]+","+p[2]+",smoothstep(0.,1.,"+p[0]+"))";break;
   case "Noise":result="fract(sin(dot(floor("+p[0]+"*8.),vec3(12.9898,78.233,39.425)))*43758.5453)";break;
   case "World Position":result="wpos";break;
   case "Relief":result="clamp("+p[0]+" * 0.035 + "+p[1]+" * 1.8, 0., 1.)";break;
   case "Slope":result="1.-clamp(normalize(mat3(inverse(vw))*NORMAL).y,0.,1.)";break;
   case "Height":result="wpos.y";break;
   case "Time":result="screen.z";break;
   case "Wind":result="vec3(env[4].xy*env[3].z,0.)";break;
   case "Season":result="fract(env[2].x/365.2422)";break;
   case "Snow":result="env[5].x";break;
   default:throw new InvalidDataException("Unsupported node");
   }
   char type=Types[n.Kind][0];
   body.AppendLine((type=='f'?"float ":type=='u'?"vec2 ":"vec3 ")+key+" = "+result+";");
   return key;
  };
  eval(doc.Nodes.Single(n=>n.Kind=="Material Output").Id);
  var unused=map.Keys.Except(used).ToArray();
  note=unused.Length>0?"Unused nodes   "+String.Join(", ",unused):"Graph valid";
  return body.ToString();
 }
}
