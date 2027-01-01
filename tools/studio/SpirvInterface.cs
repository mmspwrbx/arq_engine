using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;

// Compare the externally visible fragment ABI, independent of the compiler's internal IDs.
// Only inspect modules emitted by the trusted local compiler or shipped by the project.
static class SpirvInterface {
 sealed class Module {
  readonly Dictionary<uint,uint[]> defs=new Dictionary<uint,uint[]>();
  readonly Dictionary<uint,List<string>> decorations=new Dictionary<uint,List<string>>();
  readonly List<uint[]> vars=new List<uint[]>();
  readonly List<string> stages=new List<string>();
  readonly Dictionary<uint,string> types=new Dictionary<uint,string>();
  public Module(string path){
   using(var r=new BinaryReader(File.OpenRead(path))){
    if(r.ReadUInt32()!=0x07230203)throw new InvalidDataException("Bad SPIR-V header");
    r.BaseStream.Position=20;
    while(r.BaseStream.Position<r.BaseStream.Length){
     var h=r.ReadUInt32();int n=(int)(h>>16);uint op=h&65535;
     if(n==0)throw new InvalidDataException("Invalid SPIR-V instruction");
     var a=new uint[n];a[0]=op;
     for(int i=1;i<n;i++)a[i]=r.ReadUInt32();
     if(op>=19&&op<=33)defs[a[1]]=a;
     if(op==43)defs[a[2]]=a;
     if(op==59&&(a[3]<=3||a[3]==9||a[3]==12))vars.Add(a);
     if(op==15)stages.Add("stage:"+a[1]);
     if(op==16)stages.Add("mode:"+String.Join(",",a.Skip(2)));
     if(op==71||op==72){
      if(!decorations.ContainsKey(a[1]))decorations[a[1]]=new List<string>();
      decorations[a[1]].Add(op+":"+String.Join(",",a.Skip(2)));
     }
    }
   }
  }
  string Attr(uint id){return decorations.ContainsKey(id)?String.Join(";",decorations[id].OrderBy(s=>s)):"";}
  string Type(uint id){
   if(types.ContainsKey(id))return types[id];
   var a=defs[id];uint op=a[0];var parts=new List<string>();
   if(op==43)return "len:"+String.Join(",",a.Skip(3));
   for(int i=2;i<a.Length;i++){
    bool reference=op==30||op==28||(op==32&&i==3)||(i==2&&(op==23||op==24||op==25||op==27||op==29));
    parts.Add(reference?Type(a[i]):a[i].ToString());
   }
   return types[id]=op+"["+Attr(id)+"]("+String.Join(",",parts)+")";
  }
  public string Signature(){
   var list=vars.Select(v=>v[3]+":"+Attr(v[2])+":"+Type(v[1])).Concat(stages);
   return String.Join("\n",list.OrderBy(s=>s,StringComparer.Ordinal));
  }
 }
 public static void Check(string original,string compiled){
  if(new Module(original).Signature()!=new Module(compiled).Signature())throw new InvalidDataException("Compiled interface differs from packed stage. Preview unchanged.");
 }
}
