/* The GPS SiP call that Nothing's mtk_sip_svc.h has and mainline's does not. */
#include <linux/soc/mediatek/mtk_sip_svc.h>
#ifndef MTK_SIP_KERNEL_GPS_CONTROL
#define MTK_SIP_KERNEL_GPS_CONTROL MTK_SIP_SMC_CMD(0x537)
#endif
