package com.kraftr.launcher

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.view.MotionEvent
import android.view.View
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.hypot

class TouchEditorView(context: Context) : View(context) {
    private var layoutObj: JSONObject = JSONObject()
    private var selectedBtnId: String? = null
    var onButtonSelected: ((JSONObject?) -> Unit)? = null

    private val bgPaint = Paint().apply { color = Color.parseColor("#0A0E14") }
    private val borderPaint = Paint().apply {
        color = Color.parseColor("#2C3748")
        style = Paint.Style.STROKE
        strokeWidth = 3f
    }
    private val joyStrokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.parseColor("#16A34A")
        style = Paint.Style.STROKE
        strokeWidth = 4f
    }
    private val joyFillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(120, 22, 163, 74)
    }
    private val btnFillPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val btnStrokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 3f
    }
    private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.WHITE
        textAlign = Paint.Align.CENTER
        textSize = 26f
    }

    private var draggingTarget: String? = null // "joystick" or button id

    fun setLayoutJson(json: JSONObject) {
        layoutObj = JSONObject(json.toString())
        invalidate()
    }

    fun getLayoutJson(): JSONObject = layoutObj

    fun getSelectedButton(): JSONObject? {
        val arr = layoutObj.optJSONArray("buttons") ?: return null
        for (i in 0 until arr.length()) {
            val b = arr.optJSONObject(i) ?: continue
            if (b.optString("id") == selectedBtnId) return b
        }
        return null
    }

    fun addCustomHotbarButton() {
        val arr = layoutObj.optJSONArray("buttons") ?: JSONArray().also {
            layoutObj.put("buttons", it)
        }
        val idx = arr.length() + 1
        val newBtn = JSONObject().apply {
            put("id", "custom_$idx")
            put("label", "HB1")
            put("x", 0.5)
            put("y", 0.5)
            put("width", 0.085)
            put("height", 0.085)
            put("opacity", 0.75)
            put("shape", "rounded_rect")
            put("keycode", 49)
            put("toggleable", false)
            put("pass_through_drag", false)
        }
        arr.put(newBtn)
        selectedBtnId = newBtn.optString("id")
        onButtonSelected?.invoke(newBtn)
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        canvas.drawRect(0f, 0f, w, h, bgPaint)
        canvas.drawRect(1f, 1f, w - 1f, h - 1f, borderPaint)

        layoutObj.optJSONObject("joystick")?.let { joy ->
            if (joy.optBoolean("enabled", true)) {
                val jx = joy.optDouble("x", 0.14).toFloat() * w
                val jy = joy.optDouble("y", 0.72).toFloat() * h
                val jr = joy.optDouble("radius", 0.13).toFloat() * h
                canvas.drawCircle(jx, jy, jr, joyStrokePaint)
                canvas.drawCircle(jx, jy, jr * 0.35f, joyFillPaint)
            }
        }

        val arr = layoutObj.optJSONArray("buttons") ?: return
        for (i in 0 until arr.length()) {
            val b = arr.optJSONObject(i) ?: continue
            val cx = b.optDouble("x", 0.5).toFloat() * w
            val cy = b.optDouble("y", 0.5).toFloat() * h
            val bw = b.optDouble("width", 0.09).toFloat() * h
            val bh = b.optDouble("height", 0.09).toFloat() * h
            val opacity = b.optDouble("opacity", 0.75).toFloat()
            val alpha = (opacity * 200f).toInt().coerceIn(30, 230)
            val isSelected = b.optString("id") == selectedBtnId

            btnFillPaint.color = Color.argb(alpha, 30, 41, 59)
            btnStrokePaint.color = if (isSelected) {
                Color.parseColor("#D97706")
            } else {
                Color.parseColor("#94A3B8")
            }

            if (b.optString("shape") == "circle") {
                canvas.drawCircle(cx, cy, bw * 0.5f, btnFillPaint)
                canvas.drawCircle(cx, cy, bw * 0.5f, btnStrokePaint)
            } else {
                canvas.drawRoundRect(
                    cx - bw * 0.5f,
                    cy - bh * 0.5f,
                    cx + bw * 0.5f,
                    cy + bh * 0.5f,
                    12f,
                    12f,
                    btnFillPaint
                )
                canvas.drawRoundRect(
                    cx - bw * 0.5f,
                    cy - bh * 0.5f,
                    cx + bw * 0.5f,
                    cy + bh * 0.5f,
                    12f,
                    12f,
                    btnStrokePaint
                )
            }
            canvas.drawText(b.optString("label"), cx, cy + 9f, textPaint)
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val w = width.toFloat().coerceAtLeast(1f)
        val h = height.toFloat().coerceAtLeast(1f)
        val tx = event.x
        val ty = event.y

        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                parent?.requestDisallowInterceptTouchEvent(true)
                draggingTarget = null
                val arr = layoutObj.optJSONArray("buttons")
                if (arr != null) {
                    for (i in 0 until arr.length()) {
                        val b = arr.optJSONObject(i) ?: continue
                        val cx = b.optDouble("x").toFloat() * w
                        val cy = b.optDouble("y").toFloat() * h
                        val half = (b.optDouble("width", 0.09).toFloat() * h) * 0.6f
                        if (abs(tx - cx) <= half && abs(ty - cy) <= half) {
                            val id = b.optString("id")
                            draggingTarget = id
                            selectedBtnId = id
                            onButtonSelected?.invoke(b)
                            invalidate()
                            return true
                        }
                    }
                }
                layoutObj.optJSONObject("joystick")?.let { joy ->
                    val jx = joy.optDouble("x", 0.14).toFloat() * w
                    val jy = joy.optDouble("y", 0.72).toFloat() * h
                    val jr = joy.optDouble("radius", 0.13).toFloat() * h
                    if (hypot((tx - jx).toDouble(), (ty - jy).toDouble()) <= jr * 1.2) {
                        draggingTarget = "joystick"
                        return true
                    }
                }
            }

            MotionEvent.ACTION_MOVE -> {
                val nx = (tx / w).toDouble().coerceIn(0.05, 0.95)
                val ny = (ty / h).toDouble().coerceIn(0.06, 0.94)
                if (draggingTarget == "joystick") {
                    layoutObj.optJSONObject("joystick")?.apply {
                        put("x", nx)
                        put("y", ny)
                    }
                    invalidate()
                } else if (draggingTarget != null) {
                    val arr = layoutObj.optJSONArray("buttons") ?: return true
                    for (i in 0 until arr.length()) {
                        val b = arr.optJSONObject(i) ?: continue
                        if (b.optString("id") == draggingTarget) {
                            b.put("x", nx)
                            b.put("y", ny)
                            break
                        }
                    }
                    invalidate()
                }
            }

            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                parent?.requestDisallowInterceptTouchEvent(false)
                draggingTarget = null
            }
        }
        return true
    }
}
