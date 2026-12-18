#include "accesspreview.h"
QString AccessPreview::outcome(int scenario,bool revoked) const {
 if(revoked)return QStringLiteral("Blocked in rehearsal: simulated consent withdrawn.");
 switch(scenario){
 case 0:return QStringLiteral("Review example inventory disclosure: synthetic records only.");
 case 1:return QStringLiteral("Review example change proposal locally: no operation is executed.");
 case 2:return QStringLiteral("Blocked in rehearsal: unrecognized resource.");
 case 3:return QStringLiteral("Blocked in rehearsal: simulated consent expired.");
 default:return QStringLiteral("Blocked in rehearsal: unsupported scenario.");
 }
}
