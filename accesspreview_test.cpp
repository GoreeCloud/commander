#include "accesspreview.h"
#include <QCoreApplication>
#include <QDebug>
int main(int argc,char **argv){
 QCoreApplication app(argc,argv);AccessPreview p;
 int n=0,bad=0;
 auto check=[&](bool ok,const char *label){++n;if(!ok)++bad;qInfo()<<(ok?"PASS":"FAIL")<<label;};
 check(p.outcome(0,false).contains("synthetic records only"),"inventory rehearsal");
 check(p.outcome(1,false).contains("no operation is executed"),"proposal rehearsal");
 check(p.outcome(2,false).contains("unrecognized resource"),"unknown resource");
 check(p.outcome(3,false).contains("consent expired"),"expired consent");
 check(p.outcome(-1,false).contains("unsupported scenario"),"invalid negative scenario");
 check(p.outcome(99,false).contains("unsupported scenario"),"invalid positive scenario");
 for(int i=0;i<4;++i)check(p.outcome(i,true).contains("withdrawn"),"withdrawal precedence");
 qInfo()<<n-bad<<"/"<<n;return bad?1:0;
}
