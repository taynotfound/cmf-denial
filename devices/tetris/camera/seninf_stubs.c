// SPDX-License-Identifier: GPL-2.0
/*
 * The few downstream helpers the vendor SENINF register code
 * (mtk_cam-seninf-hw_phy_3_1.c) calls outside itself. Only the mux
 * numbering matters for capture; the rest are debug paths.
 */
#include <linux/module.h>
#include "mtk_cam-seninf.h"
#include "mtk_cam-seninf-route.h"
#include "mtk_cam-seninf-tsrec.h"

#define SAT_MUX_FACTOR 8
#define RAW_MUX_FACTOR 4

/* Same as downstream mux2mux_vr_() for DTs that give muxvr ranges. */
int mux2mux_vr(struct seninf_ctx *ctx, int mux, int cammux, int vc_idx)
{
	struct seninf_core *c = ctx->core;
	struct seninf_struct_pair *m = c->mux_range, *v = c->muxvr_range;
	struct seninf_struct_pair *cm = c->cammux_range;

	if (mux >= m[TYPE_CAMSV_SAT].first && mux <= m[TYPE_CAMSV_SAT].second) {
		int vr = (mux - m[TYPE_CAMSV_SAT].first) * SAT_MUX_FACTOR +
			 v[TYPE_CAMSV_SAT].first;

		if (cammux >= cm[TYPE_CAMSV_SAT].first && cammux <= cm[TYPE_CAMSV_SAT].second)
			vr += vc_idx;
		return vr;
	}
	if (mux >= m[TYPE_CAMSV_NORMAL].first && mux <= m[TYPE_CAMSV_NORMAL].second)
		return mux - m[TYPE_CAMSV_NORMAL].first + v[TYPE_CAMSV_NORMAL].first;
	if (mux >= m[TYPE_RAW].first && mux <= m[TYPE_RAW].second) {
		int vr = (mux - m[TYPE_RAW].first) * RAW_MUX_FACTOR + v[TYPE_RAW].first;

		if (cammux >= cm[TYPE_RAW].first && cammux <= cm[TYPE_RAW].second)
			vr += vc_idx;
		return vr;
	}
	if (mux >= m[TYPE_PDP].first && mux <= m[TYPE_PDP].second)
		return mux - m[TYPE_PDP].first + v[TYPE_PDP].first;
	return mux;
}

int mux_vr2mux(struct seninf_ctx *ctx, int mux_vr)
{
	struct seninf_core *c = ctx->core;
	struct seninf_struct_pair *m = c->mux_range, *v = c->muxvr_range;

	if (mux_vr >= v[TYPE_CAMSV_SAT].first && mux_vr <= v[TYPE_CAMSV_SAT].second)
		return m[TYPE_CAMSV_SAT].first +
		       (mux_vr - v[TYPE_CAMSV_SAT].first) / SAT_MUX_FACTOR;
	if (mux_vr >= v[TYPE_CAMSV_NORMAL].first && mux_vr <= v[TYPE_CAMSV_NORMAL].second)
		return m[TYPE_CAMSV_NORMAL].first + mux_vr - v[TYPE_CAMSV_NORMAL].first;
	if (mux_vr >= v[TYPE_RAW].first && mux_vr <= v[TYPE_RAW].second)
		return m[TYPE_RAW].first + (mux_vr - v[TYPE_RAW].first) / RAW_MUX_FACTOR;
	if (mux_vr >= v[TYPE_PDP].first && mux_vr <= v[TYPE_PDP].second)
		return m[TYPE_PDP].first + mux_vr - v[TYPE_PDP].first;
	return mux_vr;
}

struct seninf_vc *mtk_cam_seninf_get_vc_by_pad(struct seninf_ctx *ctx, int idx)
{
	return NULL;
}

int mtk_cam_seninf_tsrec_get_timestamp_info(const unsigned int tsrec_no,
	struct mtk_cam_seninf_tsrec_timestamp_info *ts_info)
{
	return -ENODEV;
}

void mtk_cam_sensor_get_frame_cnt(struct seninf_ctx *ctx, u32 *frame_cnt)
{
	*frame_cnt = 0;
}

int seninf_get_fmeter_clk(struct seninf_core *core, int clk_fmeter_idx,
			  unsigned int *out_clk)
{
	*out_clk = 0;
	return -ENODEV;
}

/* Only used by debug dumps that read sensor controls. */
struct v4l2_ctrl *v4l2_ctrl_find(struct v4l2_ctrl_handler *hdl, u32 id)
{
	return NULL;
}

s32 v4l2_ctrl_g_ctrl(struct v4l2_ctrl *ctrl)
{
	return 0;
}
