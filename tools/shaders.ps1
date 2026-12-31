param([string]$Library,[string[]]$Sources)
$ErrorActionPreference="Stop"
$lib=(Resolve-Path $Library).Path
if(-not ("CompilerARQ" -as [type])){
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.IO;
public static class CompilerARQ {
 const string lib=@"$lib";
 [DllImport(lib)]static extern IntPtr shaderc_compiler_initialize();
 [DllImport(lib)]static extern IntPtr shaderc_compile_into_spv(IntPtr c,byte[] b,UIntPtr l,int kind,string path,string entry,IntPtr opt);
 [DllImport(lib)]static extern int shaderc_result_get_compilation_status(IntPtr r);
 [DllImport(lib)]static extern IntPtr shaderc_result_get_error_message(IntPtr r);
 [DllImport(lib)]static extern IntPtr shaderc_result_get_bytes(IntPtr r);
 [DllImport(lib)]static extern UIntPtr shaderc_result_get_length(IntPtr r);
 [DllImport(lib)]static extern void shaderc_result_release(IntPtr r);
 [DllImport(lib)]static extern void shaderc_compiler_release(IntPtr c);
 public static void Build(string path,int k,string common){
 var c=shaderc_compiler_initialize();
 var source=File.ReadAllText(path);
 foreach(string name in new[]{"lighting","sky_layers","aerial"}) {
    string marker="#include \"arq/"+name+".glsl\"";
    if(source.Contains(marker))source=source.Replace(marker,File.ReadAllText(Path.Combine(common,name+".glsl")));
 }
 var b=System.Text.Encoding.UTF8.GetBytes(source);
 var r=shaderc_compile_into_spv(c,b,(UIntPtr)b.Length,k,path,"main",IntPtr.Zero);
 try{
 if(shaderc_result_get_compilation_status(r)!=0)throw new Exception(Marshal.PtrToStringAnsi(shaderc_result_get_error_message(r)));
 var a=new byte[(int)shaderc_result_get_length(r)];Marshal.Copy(shaderc_result_get_bytes(r),a,0,a.Length);
 File.WriteAllBytes(Path.ChangeExtension(path,"spv"),a);
 }finally{shaderc_result_release(r);shaderc_compiler_release(c);}
 }
}
"@
}
foreach($file in $Sources){
 $kind=if($file.EndsWith('.c.glsl')){2}elseif($file.EndsWith('.v.glsl')){0}else{1}
 [CompilerARQ]::Build((Resolve-Path $file).Path,$kind,"$PSScriptRoot/../shaders")
}
