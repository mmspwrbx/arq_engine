// Build import tables from the installed Windows runtime when the SDK is absent.
const fs=require('fs')
for(const dll of ['kernel32','ntdll','userenv','ws2_32','dbghelp','user32','gdi32','ucrtbase','vcruntime140','vcruntime140_1','vulkan-1']){
 const b=fs.readFileSync(process.env.SystemRoot+'/System32/'+dll+'.dll')
 const u=i=>b.readUInt32LE(i),s=i=>b.readUInt16LE(i)
 const pe=u(60),base=pe+24+s(pe+20)
 function ptr(x){for(let i=base;i<base+40*s(pe+6);i+=40)if(x>=u(i+12)&&x<u(i+12)+u(i+16))return x-u(i+12)+u(i+20);throw Error(x)}
 const exp=ptr(u(pe+24+112)),names=ptr(u(exp+32)),list=[]
 for(let i=0;i<u(exp+24);i++){let j=ptr(u(names+i*4));let n=b.toString('ascii',j,b.indexOf(0,j));if(/^[_a-zA-Z][_a-zA-Z0-9]*$/.test(n))list.push(n)}
 fs.writeFileSync(process.argv[2]+'/'+dll+'.def','LIBRARY '+dll+'.dll\nEXPORTS\n'+list.join('\n')+'\n')
}
