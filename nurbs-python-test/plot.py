from geomdl import BSpline, fitting, operations
import numpy as np
import matplotlib.pyplot as plt
import time
import math

def mouse_wheel_zoom(canvas, ax):
    """Enable zooming with the mouse wheel."""
    def zoom_function(event):
        # Ignore zoom if cursor is outside plot
        if event.xdata is None or event.ydata is None:
            return
            
        # Set zoom factor based on scroll direction
        zoom = 1.2 if event.button == 'down' else 1/1.2 if event.button == 'up' else 1
        
        # Get current axis limits
        xlim, ylim = ax.get_xlim(), ax.get_ylim()
        
        # Calculate position ratios
        x_ratio = (event.xdata - xlim[0]) / (xlim[1] - xlim[0])
        y_ratio = (event.ydata - ylim[0]) / (ylim[1] - ylim[0])
        
        # Set new axis limits
        new_width = (xlim[1] - xlim[0]) * zoom
        new_height = (ylim[1] - ylim[0]) * zoom
        ax.set_xlim([event.xdata - x_ratio * new_width, event.xdata + (1-x_ratio) * new_width])
        ax.set_ylim([event.ydata - y_ratio * new_height, event.ydata + (1-y_ratio) * new_height])
        
        canvas.draw_idle()
        
    canvas.mpl_connect('scroll_event', zoom_function)

def load_airfoil_dat(filename):
    """
    Load airfoil data from a .dat file
    
    Parameters:
        filename (str): Path to the .dat file
        
    Returns:
        list: List of [x, y] coordinates
    """
    with open(filename, 'r') as f:
        # Skip the first line (header)
        next(f)
        # Read all data points
        points = []
        for line in f:
            try:
                values = line.strip().split()
                if len(values) == 2:
                    x, y = float(values[0]), float(values[1])
                    points.append([x, y])
            except ValueError:
                continue
    return points

def plot(points, curve):
    curve.delta = 0.0001
    evalpts = np.array(curve.evalpts)
    ctrlpts = np.array(curve.ctrlpts)
    pts = np.array(points)

    point_to_curve_distances = operations.point_curve_distance_batch(obj=curve, points=points)
    rms_error = math.sqrt(sum(d[0]**2 for d in point_to_curve_distances) / len(points))
    
    # Plot points together on the same graph
    fig = plt.figure(figsize=(10, 8), dpi=96)
    ax = fig.add_subplot(111)

    plt.plot(
        evalpts[:, 0],
        evalpts[:, 1],
        color="black",
        linestyle="-",
        )
    plt.plot(
        ctrlpts[:, 0],
        ctrlpts[:, 1],
        color="grey",
        alpha=0.5,
        linestyle="--",
        marker="o",
        markersize=5
        )
    plt.plot(
        pts[:, 0],
        pts[:, 1],
        linestyle="",
        color="red",
        marker="o",
        markersize=2
        )
    
    # Plot distance vectors
    for i, point_to_curve_distances in enumerate(point_to_curve_distances):
        # Extract original point and distance vector
        original_point = points[i]
        closest_point = point_to_curve_distances[2]
        
        # Draw a line from the original point to original point + vector
        plt.plot(
            [original_point[0], closest_point[0]],
            [original_point[1], closest_point[1]],
            color='blue', alpha=0.7, linewidth=1
        )
    
    plt.title(f"Number of Control Points = {curve.ctrlpts_size}, Degree = {curve.degree}, RMS Error = {rms_error}")
    plt.axis('equal')
    plt.tight_layout()
    
    # Apply mouse wheel zoom functionality
    mouse_wheel_zoom(fig.canvas, ax)
    
    plt.show()


def main():
    points = load_airfoil_dat("PW 2019 3m.dat")
    # points = load_airfoil_dat("AG34.dat")
    # points = ((0, 0), (3, 4), (-1, 4), (-4, 0), (-4, -3))
    
    control_points = (
        [1.0, 0.0],
        [0.9824280594058405, -0.00019596810132171765],
        [0.9407000026871096, 0.0008683888991625392],
        [0.8746025170721051, 0.0067244087125488934],
        [0.8015885838458314, 0.014119389820750167],
        [0.7281772880022115, 0.0220597668241165],
        [0.6548407584152687, 0.029650188575156704],
        [0.5815517394231781, 0.03652025351400055],
        [0.508165012405751, 0.042739753956080095],
        [0.4347407181400429, 0.04809211146472421],
        [0.36132353652646054, 0.05235930944091482],
        [0.28835322012081344, 0.054783011216326644],
        [0.21590623268096892, 0.05493849377955364],
        [0.145440932428518, 0.051444041682320515],
        [0.07967876520747305, 0.04309811587390853],
        [0.031710017545182795, 0.029037535960949136],
        [0.004403475008493682, 0.01233300691907029],
        [-0.002396780977287696, -0.002999455897326005],
        [0.02128350216236883, -0.013524282102033783],
        [0.06215875179468473, -0.0191977226179151],
        [0.1255817584626993, -0.023138872249789742],
        [0.1975465745576494, -0.024446543391193877],
        [0.27130207008104795, -0.024484905747626583],
        [0.34498709773440306, -0.02348983932660818],
        [0.41894921039426913, -0.021851608733699793],
        [0.492874582365818, -0.019770837032226457],
        [0.5668515213909748, -0.017432914426325913],
        [0.6407005353179541, -0.01485691312978073],
        [0.714580919784555, -0.012170047598723926],
        [0.7885558101650925, -0.009390089141350366],
        [0.8626610602877072, -0.006508652394777464],
        [0.9331703763018039, -0.0037033848748394484],
        [0.9789395909517435, -0.0013672948675798762],
        [1.0, 0.0],
    )

    knots = [0.0, 0.0, 0.0, 0.0, 0.02606696505108751, 0.061876766836557, 0.09840621666750435, 0.1349287757531162, 0.17140238568646898, 0.20776573164107764, 0.24412078611887583, 0.2806340769137971, 0.3169888470559189, 0.353153020151855, 0.3890104842725569, 0.42426224579997496, 0.45807096705892214, 0.48663483791691886, 0.49889410002122436, 0.5036159632730848, 0.5099753474327501, 0.5320459562046835, 0.5668502806364962, 0.6029803601352626, 0.6394256582861306, 0.6759302614455223, 0.7124545949441867, 0.7490717287195438, 0.7856758779873454, 0.8222145693282277, 0.8586933955392018, 0.8953287869910075, 0.9320240067481429, 0.9686956676670387, 1.0, 1.0, 1.0, 1.0]

    best_fit_curve = BSpline.Curve()
    best_fit_curve.degree = 3
    best_fit_curve.ctrlpts = control_points
    best_fit_curve.knotvector = knots
    best_fit_curve.delta = 0.0001
    best_fit_curve.evaluate()

    plot(points, best_fit_curve)
    
if __name__ == "__main__":
    main()
    